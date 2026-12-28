//! Background services in packages. Every system has its own way of describing, starting and stopping them.

use super::{Node, Scripts, Tree, pisi::python, text_file};
use crate::project::Format;
use anyhow::Result;
use installwerk_core::{
    freedesktop::{Layout, rc_name, shell_quote},
    manifest::Service,
};

/// Adds the descriptions of the services to a package, and what has to happen after installing and before removing.
pub fn add(
    services: &[&Service],
    format: Format,
    layout: &Layout,
    tree: &mut Tree,
    scripts: &mut Scripts,
) -> Result<()> {
    match format {
        Format::Xbps => runit(services, layout, tree, scripts),
        Format::Apk => openrc(services, layout, tree, scripts),
        Format::Pkg => rc(services, layout, tree, scripts),
        Format::Slackware => sysv(services, layout, tree, scripts),
        Format::Pisi => comar(services, layout, scripts),
        // People choose one of the two, and the other one does not mind.
        Format::Gpkg => {
            openrc(services, layout, tree, scripts)?;
            systemd(services, format, layout, tree, scripts)
        }
        _ => systemd(services, format, layout, tree, scripts),
    }
}

/// Most distributions.
fn systemd(
    services: &[&Service],
    format: Format,
    layout: &Layout,
    tree: &mut Tree,
    scripts: &mut Scripts,
) -> Result<()> {
    const FOLDER: &str = "/usr/lib/systemd/system";
    let (mut start, mut stop) = ("  systemctl daemon-reload\n".to_owned(), String::new());
    for service in services {
        let name = format!("{}.service", service.name);
        tree.add(&format!("{FOLDER}/{name}"), text_file(layout.unit(service, false)?, false));
        if format == Format::Eopkg {
            // Without scripts, a link has to be enough. It starts the service together with the computer.
            let link = format!("{FOLDER}/multi-user.target.wants/{name}");
            if service.automatic {
                tree.add(&link, Node::Link(format!("../{name}")));
            }
            continue;
        }
        let unit = shell_quote(&name);
        if service.automatic {
            start += &format!("  systemctl enable {unit}\n  systemctl restart {unit}\n");
        }
        stop += &format!("  systemctl disable --now {unit}\n");
    }
    if format != Format::Eopkg {
        // In containers systemd is often installed but not running.
        let guard = |body: &str| format!("if [ -d /run/systemd/system ]; then\n{body}fi\n");
        scripts.after_install += &guard(&start);
        scripts.before_remove += &guard(&stop);
    }
    Ok(())
}

/// Void: a folder with a script, and a link to it for whatever starts by itself.
fn runit(services: &[&Service], layout: &Layout, tree: &mut Tree, scripts: &mut Scripts) -> Result<()> {
    for service in services {
        let name = &service.name;
        let run = format!("#!/bin/sh\nexec 2>&1\nexec {}\n", layout.words(service)?.join(" "));
        tree.add(&format!("/etc/sv/{name}/run"), text_file(run, true));
        // The state of the service belongs into memory.
        tree.add(&format!("/etc/sv/{name}/supervise"), Node::Link(format!("/run/runit/supervise.{name}")));
        let link = format!("/etc/runit/runsvdir/default/{name}");
        if service.automatic {
            // A new service is noticed within seconds. One that runs already needs the new program.
            scripts.after_install += &format!(
                "ln -sfn /etc/sv/{name} {link}\nsv restart /etc/sv/{name} >/dev/null 2>&1 || true\n"
            );
        }
        scripts.before_remove += &format!("sv stop /etc/sv/{name} >/dev/null 2>&1 || true\nrm -f {link}\n");
    }
    Ok(())
}

/// Alpine and Gentoo.
fn openrc(services: &[&Service], layout: &Layout, tree: &mut Tree, scripts: &mut Scripts) -> Result<()> {
    let (mut start, mut stop) = (String::new(), String::new());
    for service in services {
        let name = &service.name;
        let words = layout.words(service)?;
        // It starts the program again if it ends. The shell reads these values twice.
        let script = format!(
            "#!/sbin/openrc-run\n\nname={}\nsupervisor=supervise-daemon\ncommand={}\ncommand_args={}\n\n\
             depend() {{\n\tafter net\n}}\n",
            shell_quote(&service.label.replace('\n', " ")),
            shell_quote(&words[0]),
            shell_quote(&words[1..].join(" ")),
        );
        tree.add(&format!("/etc/init.d/{name}"), text_file(script, true));
        if service.automatic {
            start += &format!("  rc-update -q add {name} default\n");
            start += &format!("  if [ -e /run/openrc/softlevel ]; then rc-service -q {name} restart; fi\n");
        }
        stop += &format!("  rc-service -q --ifstarted {name} stop || true\n");
        // It complains about every group of services that does not contain this one.
        stop += &format!("  rc-update -q -a del {name} 2>/dev/null || true\n");
    }
    // Containers usually do without it.
    let guard = |body: &str| format!("if command -v rc-update >/dev/null; then\n{body}fi\n");
    if !start.is_empty() {
        scripts.after_install += &guard(&start);
    }
    scripts.before_remove += &guard(&stop);
    Ok(())
}

/// FreeBSD. The package manager ends whatever its scripts leave running, so nothing can be started here.
fn rc(services: &[&Service], layout: &Layout, tree: &mut Tree, scripts: &mut Scripts) -> Result<()> {
    for service in services {
        let (name, variable) = (&service.name, rc_name(&service.name));
        tree.add(&format!("/usr/local/etc/rc.d/{name}"), text_file(layout.rc_script(service)?, true));
        if service.automatic {
            scripts.after_install += &format!("sysrc -q {variable}_enable=YES >/dev/null\n");
            scripts.hint += &format!("service {name} restart\n");
        }
        scripts.before_remove += &format!(
            "service {name} onestop >/dev/null 2>&1 || true\nsysrc -q -x {variable}_enable 2>/dev/null || true\n"
        );
    }
    Ok(())
}

/// Starts a program again if it fails, and gives the name of the service to the shell.
const KEEP: &str = "while ! \"$@\"; do sleep 1; done";

/// Services are only started where the system itself is running, which is not the case in containers.
fn if_booted(body: &str) -> String {
    format!("if [ \"$(cat /proc/1/comm)\" = init ]; then\n{body}fi\n")
}

/// Slackware has scripts of its own, but also starts those that other systems have had for a long time.
fn sysv(services: &[&Service], layout: &Layout, tree: &mut Tree, scripts: &mut Scripts) -> Result<()> {
    for service in services {
        let name = &service.name;
        let label = shell_quote(&service.label.replace('\n', " "));
        let words = layout.words(service)?.join(" ");
        // Everything that the program starts ends together with it, because all of them are one group.
        let script = format!(
            "#!/bin/sh\n\
             name={name}\nlabel={label}\npid=/run/$name.pid\n\n\
             running() {{\n\t[ -s $pid ] && kill -0 -- \"-$(cat $pid)\" 2>/dev/null\n}}\n\n\
             case \"$1\" in\n\
             start)\n\trunning && exit 0\n\techo \"Starting $label\"\n\
             \tsetsid sh -c '{KEEP} 2>&1 | logger -t \"$0\"' $name {words} </dev/null >/dev/null 2>&1 &\n\
             \techo $! >$pid\n\t;;\n\
             stop)\n\trunning || exit 0\n\techo \"Stopping $label\"\n\
             \tkill -- \"-$(cat $pid)\"\n\tleft=50\n\
             \twhile running && [ $left -gt 0 ]; do sleep 0.2; left=$((left - 1)); done\n\
             \trunning && kill -9 -- \"-$(cat $pid)\"\n\trm -f $pid\n\t;;\n\
             restart)\n\t\"$0\" stop\n\t\"$0\" start\n\t;;\n\
             status)\n\tif running; then echo \"$label is running\"; else echo \"$label is stopped\"; exit 3; fi\n\t;;\n\
             *)\n\techo \"usage: $0 start|stop|restart|status\"\n\texit 1\n\t;;\n\
             esac\n"
        );
        tree.add(&format!("/etc/rc.d/init.d/{name}"), text_file(script, true));
        if service.automatic {
            for (levels, start) in [("2345", "S90"), ("016", "K10")] {
                for level in levels.chars() {
                    let link = Node::Link(format!("../init.d/{name}"));
                    tree.add(&format!("/etc/rc.d/rc{level}.d/{start}{name}"), link);
                }
            }
            scripts.after_install += &if_booted(&format!("  /etc/rc.d/init.d/{name} restart\n"));
        }
        // The script does not exist any more at this moment.
        let pid = format!("/run/{name}.pid");
        scripts.before_remove += &format!(
            "if [ -s {pid} ]; then kill -- \"-$(cat {pid})\" 2>/dev/null || true; rm -f {pid}; fi\n"
        );
    }
    Ok(())
}

/// PisiLinux: a script for its own service manager.
fn comar(services: &[&Service], layout: &Layout, scripts: &mut Scripts) -> Result<()> {
    for service in services {
        // This becomes the name of an object that others can call.
        let name = rc_name(&service.name);
        let words = std::iter::once(&service.target).chain(&service.args);
        let words: Vec<String> =
            words.map(|part| Ok(python(&(layout.fill)(part)?))).collect::<Result<_>>()?;
        let script = format!(
            "# -*- coding: utf-8 -*-\n\
             import os\nimport signal\n\nfrom comar.service import *\n\n\
             serviceType = \"server\"\nserviceDesc = _({{\"en\": {}}})\nserviceDefault = \"{}\"\n\n\
             PID = \"/run/{name}.pid\"\n\n\n\
             @synchronized\ndef start():\n    \
             startService(command=\"/bin/sh\", args=[\"-c\", {}, {}, {}],\n                 \
             pidfile=PID, makepid=True, detach=True, donotify=True)\n\n\n\
             @synchronized\ndef stop():\n    \
             if status():\n        \
             # Everything that the program has started ends together with it.\n        \
             os.killpg(int(open(PID).read()), signal.SIGTERM)\n        \
             notify(\"System.Service\", \"Changed\", (script(), \"stopped\"))\n    \
             if os.path.exists(PID):\n        os.unlink(PID)\n\n\n\
             def status():\n    return isServiceRunning(PID)\n",
            python(&service.label.replace('\n', " ")),
            if service.automatic { "on" } else { "off" },
            python(KEEP),
            python(&service.name),
            words.join(", "),
        );
        scripts.services.push((name.clone(), script));
        if service.automatic {
            // Whoever has switched it off does not want it to come back with a new version.
            scripts.after_install += &if_booted(&format!(
                "  if [ -e /etc/mudur/services/enabled/{name} ]; then \
                 hav call {name} System.Service start >/dev/null 2>&1 || true; fi\n"
            ));
        }
        scripts.before_remove += &format!("rm -f /etc/mudur/services/*/{name}\n");
    }
    Ok(())
}
