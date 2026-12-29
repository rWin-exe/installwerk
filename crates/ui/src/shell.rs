//! The window: connects egui, the renderer and the operating system.

use crate::{
    mirror,
    raster::{Canvas, Renderer},
    screen::{self, Area},
};
use anyhow::{Context as _, Result};
use egui::{Context, ThemePreference, Ui, Vec2, ViewportId};
use egui_winit::accesskit_winit;
use std::{
    num::NonZeroU32,
    rc::Rc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    window::{Icon, Window, WindowButtons, WindowId},
};

pub struct Options {
    pub title: String,
    pub size: Vec2,
    /// `None`: the size is fixed.
    pub min_size: Option<Vec2>,
    /// Width, height and RGBA pixels.
    pub icon: Option<(u32, u32, Vec<u8>)>,
}

/// The contents of a window.
pub trait View {
    fn ui(&mut self, ui: &mut Ui);

    /// Somebody wants to close the window. `false` keeps it open.
    fn close_requested(&mut self) -> bool {
        true
    }

    /// Whether the window should close by itself.
    fn finished(&self) -> bool {
        false
    }

    /// A new title, if it has changed.
    fn title(&mut self) -> Option<String> {
        None
    }
}

/// Opens the window and returns when it is closed. Fails if there is no screen.
pub fn run(options: Options, create: impl FnOnce(&Context) -> Box<dyn View>) -> Result<()> {
    check_screen()?;
    let events = EventLoop::<Event>::with_user_event().build().context("there is no screen")?;
    let ctx = Context::default();
    // Larger contents would push the buttons out of a window with a fixed size.
    ctx.options_mut(|o| o.zoom_with_keyboard = options.min_size.is_some());
    let proxy = events.create_proxy();
    let waker = proxy.clone();
    ctx.set_request_repaint_callback(move |info| {
        let _ = waker.send_event(Event::Repaint(info.delay));
    });
    let view = create(&ctx);
    let mut app = App { ctx, proxy, options, view, window: None, repaint_at: None, error: None };
    events.run_app(&mut app).context("the window was closed unexpectedly")?;
    app.error.map_or(Ok(()), Err)
}

enum Event {
    Repaint(Duration),
    Accessibility(accesskit_winit::Event),
}

impl From<accesskit_winit::Event> for Event {
    fn from(event: accesskit_winit::Event) -> Self {
        Event::Accessibility(event)
    }
}

struct App {
    ctx: Context,
    proxy: EventLoopProxy<Event>,
    options: Options,
    view: Box<dyn View>,
    window: Option<Open>,
    repaint_at: Option<Instant>,
    error: Option<anyhow::Error>,
}

struct Open {
    window: Rc<Window>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
    input: egui_winit::State,
    renderer: Renderer,
}

impl App {
    fn open(&mut self, events: &ActiveEventLoop) -> Result<Open> {
        let size = |v: Vec2| LogicalSize::new(f64::from(v.x), f64::from(v.y));
        let resizable = self.options.min_size.is_some();
        let mut attributes = Window::default_attributes()
            .with_title(&self.options.title)
            .with_inner_size(size(self.options.size))
            .with_min_inner_size(size(self.options.min_size.unwrap_or(self.options.size)))
            .with_resizable(resizable)
            .with_enabled_buttons(if resizable {
                WindowButtons::all()
            } else {
                WindowButtons::CLOSE | WindowButtons::MINIMIZE
            })
            // The screen reader has to be connected before the window appears.
            .with_visible(false);
        if let Some((width, height, rgba)) = self.options.icon.take() {
            attributes = attributes.with_window_icon(Icon::from_rgba(rgba, width, height).ok());
        }
        let window = Rc::new(events.create_window(attributes)?);
        self.place(&window);
        let fail = |e: softbuffer::SoftBufferError| anyhow::anyhow!("cannot draw into the window: {e}");
        let display = softbuffer::Context::new(window.clone()).map_err(fail)?;
        let surface = softbuffer::Surface::new(&display, window.clone()).map_err(fail)?;
        let scale = window.scale_factor() as f32;
        let theme = window.theme().or_else(system_theme);
        let mut input =
            egui_winit::State::new(self.ctx.clone(), ViewportId::ROOT, &window, Some(scale), theme, None);
        input.init_accesskit(events, &window, self.proxy.clone());
        window.set_visible(true);
        Ok(Open { window, surface, input, renderer: Renderer::default() })
    }

    /// Puts the window into the middle of the free space on the screen.
    fn place(&self, window: &Window) {
        let monitor = window.current_monitor().or_else(|| window.primary_monitor());
        let Some(monitor) = monitor.or_else(|| window.available_monitors().next()) else { return };
        let scale = window.scale_factor();
        let (corner, area) = (monitor.position(), monitor.size());
        let screen = Area {
            x: corner.x.into(),
            y: corner.y.into(),
            width: area.width.into(),
            height: area.height.into(),
        };
        let (inner, outer) = (window.inner_size(), window.outer_size());
        // Some systems add the title bar later.
        let title = f64::from(outer.height.saturating_sub(inner.height)).max(32.0 * scale);
        let frame = (f64::from(outer.width.saturating_sub(inner.width)), title);
        let pixels = |v: Vec2| (f64::from(v.x) * scale, f64::from(v.y) * scale);
        let least = pixels(self.options.min_size.unwrap_or(self.options.size));
        let fit = screen::fit(screen.without_bars(scale), frame, pixels(self.options.size), least);
        if fit.zoom < 1.0 {
            self.ctx.options_mut(|o| o.zoom_factor = fit.zoom as f32);
            let least = (least.0 * fit.zoom, least.1 * fit.zoom);
            window.set_min_inner_size(Some(PhysicalSize::new(least.0 as u32, least.1 as u32)));
        }
        let size = PhysicalSize::new(fit.size.0 as u32, fit.size.1 as u32);
        if size != inner {
            let _ = window.request_inner_size(size);
        }
        window.set_outer_position(PhysicalPosition::new(fit.corner.0 as i32, fit.corner.1 as i32));
    }

    fn draw(&mut self) -> Result<()> {
        let Some(open) = &mut self.window else { return Ok(()) };
        let size = open.window.inner_size();
        let (Some(width), Some(height)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return Ok(());
        };
        let input = open.input.take_egui_input(&open.window);
        let view = &mut self.view;
        let mut output = mirror::run(&self.ctx, input, |ui| view.ui(ui));
        open.input.handle_platform_output(&open.window, output.platform_output);
        if let Some(title) = self.view.title() {
            open.window.set_title(&title);
        }
        // Title bar and window follow the theme of the project.
        let theme = match self.ctx.options(|o| o.theme_preference) {
            ThemePreference::System => None,
            ThemePreference::Dark => Some(winit::window::Theme::Dark),
            ThemePreference::Light => Some(winit::window::Theme::Light),
        };
        if theme.is_some() && open.window.theme() != theme {
            open.window.set_theme(theme);
        }

        open.renderer.update(&mut output.textures_delta);
        let primitives = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        let fail = |e: softbuffer::SoftBufferError| anyhow::anyhow!("cannot draw into the window: {e}");
        open.surface.resize(width, height).map_err(fail)?;
        let mut buffer = open.surface.buffer_mut().map_err(fail)?;
        buffer.fill(0);
        let mut canvas =
            Canvas { pixels: &mut buffer, width: size.width as usize, height: size.height as usize };
        open.renderer.paint(&mut canvas, output.pixels_per_point, &primitives);
        open.renderer.free(output.textures_delta);
        open.window.pre_present_notify();
        buffer.present().map_err(fail)?;
        Ok(())
    }
}

impl ApplicationHandler<Event> for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        match self.open(events) {
            Ok(open) => {
                open.window.request_redraw();
                self.window = Some(open);
            }
            Err(e) => {
                self.error = Some(e);
                events.exit();
            }
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(open) = &mut self.window else { return };
        // Drawing is reported as a reason for drawing as well; without the exception it would never end.
        let response = open.input.on_window_event(&open.window, &event);
        if response.repaint && event != WindowEvent::RedrawRequested {
            open.window.request_redraw();
        }
        match event {
            WindowEvent::CloseRequested => {
                if self.view.close_requested() {
                    events.exit();
                }
                open.window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                self.repaint_at = None;
                if let Err(e) = self.draw() {
                    self.error = Some(e);
                    events.exit();
                }
                if self.view.finished() {
                    events.exit();
                }
            }
            _ => {}
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, event: Event) {
        let Some(open) = &mut self.window else { return };
        match event {
            Event::Repaint(delay) if delay.is_zero() => open.window.request_redraw(),
            Event::Repaint(delay) => {
                if let Some(time) = Instant::now().checked_add(delay) {
                    self.repaint_at = Some(self.repaint_at.map_or(time, |old| old.min(time)));
                }
            }
            Event::Accessibility(event) => {
                match event.window_event {
                    accesskit_winit::WindowEvent::InitialTreeRequested => self.ctx.enable_accesskit(),
                    accesskit_winit::WindowEvent::ActionRequested(request) => {
                        open.input.on_accesskit_action_request(request);
                    }
                    accesskit_winit::WindowEvent::AccessibilityDeactivated => self.ctx.disable_accesskit(),
                }
                open.window.request_redraw();
            }
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let flow = match self.repaint_at {
            Some(time) if time <= Instant::now() => {
                self.repaint_at = None;
                if let Some(open) = &self.window {
                    open.window.request_redraw();
                }
                ControlFlow::Wait
            }
            Some(time) => ControlFlow::WaitUntil(time),
            None => ControlFlow::Wait,
        };
        events.set_control_flow(flow);
    }
}

/// Says why there can be no window. It needs libraries for the keyboard, and small desktops do not have all of them:
/// winit would end the whole program then, and nobody would learn why.
#[cfg(all(unix, not(target_os = "macos")))]
fn check_screen() -> Result<()> {
    use xkbcommon_dl::{x11::xkbcommon_x11_option, xkbcommon_option};
    let set = |name: &str| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    let wayland = set("WAYLAND_DISPLAY") || set("WAYLAND_SOCKET");
    // Servers do not have the libraries either, but they would not help there.
    anyhow::ensure!(
        wayland || set("DISPLAY"),
        "there is no screen: neither WAYLAND_DISPLAY nor DISPLAY is set"
    );
    anyhow::ensure!(xkbcommon_option().is_some(), "the library libxkbcommon.so.0 is missing");
    anyhow::ensure!(
        wayland || xkbcommon_x11_option().is_some(),
        "the library libxkbcommon-x11.so.0 is missing"
    );
    Ok(())
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
fn check_screen() -> Result<()> {
    Ok(())
}

/// Linux desktops announce their preference in different ways.
#[cfg(all(unix, not(target_os = "macos")))]
fn system_theme() -> Option<winit::window::Theme> {
    let run = |program: &str, args: &[&str]| {
        let output = std::process::Command::new(program).args(args).output().ok()?;
        output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
    };
    let portal = run(
        "busctl",
        &[
            "--user",
            "--timeout=1",
            "call",
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings",
            "Read",
            "ss",
            "org.freedesktop.appearance",
            "color-scheme",
        ],
    );
    let dark = match portal {
        Some(answer) => answer.trim_end().ends_with('1'),
        None => run("gsettings", &["get", "org.gnome.desktop.interface", "color-scheme"])?.contains("dark"),
    };
    Some(if dark { winit::window::Theme::Dark } else { winit::window::Theme::Light })
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
fn system_theme() -> Option<winit::window::Theme> {
    None
}
