//! Background services in packages. Every system has its own way of describing, starting and stopping them.

use super::{Node, Scripts, Tree, text_file};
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

/// Alpine.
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
