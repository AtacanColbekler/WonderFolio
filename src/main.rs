#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ai;
mod deepl;
mod diagnostics;
mod file_browser;
mod flux;
mod library;
mod local_ai;
mod native_llm;
mod reader;
mod reading_store;
mod scene_ai;

use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Button, CentralPanel, Color32, ColorImage, CornerRadius, CursorIcon,
    FontData, FontDefinitions, FontFamily, FontId, Frame, Key, Label, Layout, Margin, Mesh,
    Painter, Pos2, Rect, RichText, Sense, Shape, Stroke, TextEdit, TextureHandle, TextureOptions,
    Theme, Ui, UiBuilder, Vec2, ViewportBuilder, ViewportCommand, pos2, vec2,
};

/// Change this to your app's name.
const APP_NAME: &str = "WonderFolio";

/// The scene behind the login. Replace the file to show another picture.
const SCENE: &[u8] = include_bytes!("../assets/scene.jpg");
/// Where the lantern is in that picture, as fractions of its width and height.
const LANTERN: Vec2 = vec2(0.376, 0.700);

const CREAM: Color32 = Color32::from_rgb(244, 232, 211);
const MUTED: Color32 = Color32::from_rgb(170, 154, 132);
const AMBER: Color32 = Color32::from_rgb(226, 160, 82);
const AMBER_HOVER: Color32 = Color32::from_rgb(244, 184, 108);
const DARK: Color32 = Color32::from_rgb(20, 13, 8);
const ERROR: Color32 = Color32::from_rgb(255, 150, 130);

const FIELD_HEIGHT: f32 = 42.0;
const BUTTON_WIDTH: f32 = 150.0;
const CHARS_PER_SECOND: f64 = 32.0;

struct Texts {
    window_title: &'static str,
    tagline: &'static str,
    story: &'static str,
    email: &'static str,
    password: &'static str,
    show: &'static str,
    hide: &'static str,
    remember: &'static str,
    forgot: &'static str,
    sign_in: &'static str,
    signing_in: &'static str,
    create_account: &'static str,
    bad_email: &'static str,
    no_password: &'static str,
    wrong_login: &'static str,
}

const TR: Texts = Texts {
    window_title: "Giriş yap",
    tagline: "Okuduğunuz hikâye, gözünüzün önünde.",
    story: "Uyuyor gibi yaptı. Kapıdaki örtülü ziyaretçi kıpırdamadan bekliyordu.",
    email: "E-posta",
    password: "Şifre",
    show: "Şifreyi göster",
    hide: "Şifreyi gizle",
    remember: "Beni hatırla",
    forgot: "Şifremi unuttum",
    sign_in: "Hikâyeye gir",
    signing_in: "Açılıyor...",
    create_account: "Hesap oluştur",
    bad_email: "Geçerli bir e-posta adresi girin.",
    no_password: "Şifrenizi girin.",
    wrong_login: "E-posta veya şifre hatalı.",
};

const EN: Texts = Texts {
    window_title: "Sign in",
    tagline: "The story you read, before your eyes.",
    story: "He pretended to sleep. The veiled visitor waited in the doorway, perfectly still.",
    email: "Email",
    password: "Password",
    show: "Show password",
    hide: "Hide password",
    remember: "Remember me",
    forgot: "Forgot password?",
    sign_in: "Enter the story",
    signing_in: "Opening...",
    create_account: "Create account",
    bad_email: "Enter a valid email address.",
    no_password: "Enter your password.",
    wrong_login: "Incorrect email or password.",
};

#[derive(Clone, Copy, Default, PartialEq)]
enum Lang {
    #[default]
    Tr,
    En,
}

impl Lang {
    fn texts(self) -> &'static Texts {
        match self {
            Lang::Tr => &TR,
            Lang::En => &EN,
        }
    }
}

#[derive(Clone, Copy)]
enum LoginError {
    BadEmail,
    NoPassword,
    WrongLogin,
}

fn main() -> eframe::Result {
    diagnostics::event("Application started");
    let options = eframe::NativeOptions {
        // 16:9 like the picture, so it is barely cropped at the default size.
        viewport: ViewportBuilder::default()
            .with_title(window_title(Lang::default()))
            .with_inner_size([1280.0, 720.0])
            .with_min_inner_size([900.0, 560.0]),
        ..Default::default()
    };

    eframe::run_native(
        "ebook-login",
        options,
        Box::new(|cc| {
            setup_fonts(&cc.egui_ctx);
            setup_style(&cc.egui_ctx);
            Ok(Box::new(LoginApp::new(&cc.egui_ctx)?))
        }),
    )
}

fn window_title(lang: Lang) -> String {
    format!("{APP_NAME} - {}", lang.texts().window_title)
}

/// Literata (SIL Open Font License) is a typeface designed for e-book reading.
fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "literata".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/Literata.ttf"
        ))),
    );
    fonts
        .families
        .insert(FontFamily::Name("book".into()), vec!["literata".into()]);
    ctx.set_fonts(fonts);
}

fn book(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("book".into()))
}

fn setup_style(ctx: &egui::Context) {
    ctx.set_theme(Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(10.0, 8.0);
        style.spacing.icon_width = 17.0;

        let v = &mut style.visuals;
        v.text_edit_bg_color = Some(Color32::from_black_alpha(170));
        v.weak_text_color = Some(MUTED); // placeholder text
        v.selection.bg_fill = Color32::from_rgb(120, 76, 36);
        v.selection.stroke = Stroke::new(1.5, AMBER); // focused text field border

        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
        ] {
            w.corner_radius = CornerRadius::same(21);
            w.expansion = 0.0;
            w.fg_stroke.color = CREAM;
        }
        v.widgets.inactive.bg_fill = Color32::from_black_alpha(170); // checkbox
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(104, 82, 60));
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, MUTED);
        v.widgets.active.bg_stroke = Stroke::new(1.5, AMBER);
    });
}

struct LoginApp {
    scene: TextureHandle,
    opened: Instant,
    story_started: Instant,
    lang: Lang,
    email: String,
    password: String,
    show_password: bool,
    remember_me: bool,
    error: Option<LoginError>,
    pending_since: Option<Instant>,
    signed_in: bool,
    library: library::Library,
}

impl LoginApp {
    fn new(ctx: &egui::Context) -> Result<Self, image::ImageError> {
        let pixels = image::load_from_memory(SCENE)?.to_rgb8();
        let size = [pixels.width() as usize, pixels.height() as usize];
        let scene = ctx.load_texture(
            "scene",
            ColorImage::from_rgb(size, pixels.as_raw()),
            TextureOptions::LINEAR,
        );
        Ok(Self {
            scene,
            opened: Instant::now(),
            story_started: Instant::now(),
            lang: Lang::default(),
            email: String::new(),
            password: String::new(),
            show_password: false,
            remember_me: false,
            error: None,
            pending_since: None,
            signed_in: false,
            library: library::Library::default(),
        })
    }
}

impl eframe::App for LoginApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.poll_login();
        // About 30 frames per second for the flame and the typed line.
        ui.ctx().request_repaint_after(Duration::from_millis(33));

        CentralPanel::default().frame(Frame::NONE).show(ui, |ui| {
            let screen = ui.max_rect();
            if self.signed_in {
                self.library_page(ui, screen);
            } else {
                self.paint_backdrop(ui, screen);
                self.header(ui, screen);
                self.dock(ui, screen);
            }
        });
    }
}

impl LoginApp {
    fn library_page(&mut self, ui: &mut Ui, screen: Rect) {
        // The same scene, heavily dimmed, ties the two pages together.
        ui.painter().image(
            self.scene.id(),
            screen,
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            Color32::from_gray(45),
        );

        let lang = self.lang;
        let sign_out = self.library.ui(ui, screen, &mut self.lang);
        if self.lang != lang {
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::Title(window_title(self.lang)));
        }
        if sign_out {
            self.signed_in = false;
            self.email.clear();
            reading_store::BookStore::forget_last();
            self.library = library::Library::default();
            self.story_started = Instant::now();
        }
    }

    fn paint_backdrop(&self, ui: &Ui, screen: Rect) {
        let painter = ui.painter_at(screen);
        let time = self.opened.elapsed().as_secs_f32();

        // Scale to cover the window, slightly larger to leave room for parallax.
        let source = self.scene.resolution_vec2();
        let scale = (screen.width() / source.x).max(screen.height() / source.y) * 1.025;
        let size = source * scale;

        // The picture drifts a few pixels against the mouse.
        let pointer = ui
            .input(|i| i.pointer.hover_pos())
            .unwrap_or(screen.center());
        let offset = pointer - screen.center();
        let smooth = |id: &str, value: f32| {
            ui.ctx()
                .animate_value_with_time(egui::Id::unique(id), value, 0.4)
        };
        let shift = vec2(
            smooth("shift_x", -12.0 * offset.x / screen.width()),
            smooth("shift_y", -8.0 * offset.y / screen.height()),
        );
        let image = Rect::from_center_size(screen.center() + shift, size);

        painter.image(
            self.scene.id(),
            image,
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            Color32::WHITE,
        );

        // Lantern flicker; it flares while signing in.
        let flicker = 0.75
            + 0.15 * (time * 7.3).sin()
            + 0.07 * (time * 17.9).sin()
            + 0.03 * (time * 31.0).sin();
        let flare = match self.pending_since {
            Some(since) => 1.0 + since.elapsed().as_secs_f32() * 1.6,
            None => 1.0,
        };
        let lantern = image.min + image.size() * LANTERN;
        glow(
            &painter,
            lantern,
            image.width() * 0.11 * flare,
            46.0 * flicker,
        );
        glow(
            &painter,
            lantern,
            image.width() * 0.035 * flare,
            60.0 * flicker,
        );

        // Darken the top and bottom so that text stays readable.
        let fade = |top: f32, bottom: f32, from: u8, to: u8| {
            let y = |f: f32| screen.top() + screen.height() * f;
            vertical_gradient(
                Rect::from_min_max(pos2(screen.left(), y(top)), pos2(screen.right(), y(bottom))),
                Color32::from_black_alpha(from),
                Color32::from_black_alpha(to),
            )
        };
        painter.add(fade(0.0, 0.22, 170, 0));
        painter.add(fade(0.58, 0.77, 0, 190));
        painter.add(fade(0.77, 1.0, 190, 248));
    }

    fn header(&mut self, ui: &mut Ui, screen: Rect) {
        let painter = ui.painter_at(screen);
        let origin = screen.min + vec2(36.0, 26.0);
        painter.text(origin, Align2::LEFT_TOP, APP_NAME, book(30.0), CREAM);
        painter.text(
            origin + vec2(0.0, 42.0),
            Align2::LEFT_TOP,
            self.lang.texts().tagline,
            book(14.0),
            MUTED,
        );

        let area = Rect::from_min_size(pos2(screen.right() - 130.0, origin.y), vec2(100.0, 24.0));
        ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for (lang, code) in [(Lang::En, "EN"), (Lang::Tr, "TR")] {
                    let color = if self.lang == lang { AMBER } else { MUTED };
                    if text_button(ui, code, color).clicked() && self.lang != lang {
                        self.lang = lang;
                        self.story_started = Instant::now();
                        ui.ctx()
                            .send_viewport_cmd(ViewportCommand::Title(window_title(lang)));
                    }
                }
            });
        });
    }

    /// The story line, typed like a subtitle, with the login row under it.
    fn dock(&mut self, ui: &mut Ui, screen: Rect) {
        let t = self.lang.texts();
        let width = (screen.width() - 72.0).min(760.0);
        let left = screen.center().x - width / 2.0;

        let typed = (self.story_started.elapsed().as_secs_f64() * CHARS_PER_SECOND) as usize;
        let line: String = t.story.chars().take(typed).collect();
        ui.painter().text(
            pos2(screen.center().x, screen.bottom() - 146.0),
            Align2::CENTER_CENTER,
            &line,
            book(18.0),
            CREAM,
        );

        if let Some(error) = self.error {
            let message = match error {
                LoginError::BadEmail => t.bad_email,
                LoginError::NoPassword => t.no_password,
                LoginError::WrongLogin => t.wrong_login,
            };
            ui.painter().text(
                pos2(screen.center().x, screen.bottom() - 115.0),
                Align2::CENTER_CENTER,
                message,
                FontId::proportional(14.0),
                ERROR,
            );
        }

        let area = Rect::from_min_size(pos2(left, screen.bottom() - 96.0), vec2(width, 80.0));
        ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
            self.login_row(ui, width);
        });
    }

    fn login_row(&mut self, ui: &mut Ui, width: f32) {
        let t = self.lang.texts();
        let busy = self.pending_since.is_some();
        let mut submit = false;
        let field_width = (width - BUTTON_WIDTH - 2.0 * ui.spacing().item_spacing.x) / 2.0;

        ui.add_enabled_ui(!busy, |ui| {
            ui.horizontal(|ui| {
                let email = ui.add_sized(
                    [field_width, FIELD_HEIGHT],
                    TextEdit::singleline(&mut self.email)
                        .hint_text(t.email)
                        .text_color(CREAM)
                        .align(Align2::LEFT_CENTER)
                        .margin(Margin::symmetric(18, 0)),
                );
                submit |= enter_pressed(ui, &email);

                let password = ui.add_sized(
                    [field_width, FIELD_HEIGHT],
                    TextEdit::singleline(&mut self.password)
                        .password(!self.show_password)
                        .hint_text(t.password)
                        .text_color(CREAM)
                        .align(Align2::LEFT_CENTER)
                        .margin(Margin::symmetric(18, 0)),
                );
                submit |= enter_pressed(ui, &password);

                submit |= primary_button(ui, if busy { t.signing_in } else { t.sign_in });
            });

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                ui.checkbox(
                    &mut self.remember_me,
                    RichText::new(t.remember).color(MUTED),
                );
                ui.add_space(12.0);
                let toggle = if self.show_password { t.hide } else { t.show };
                if text_button(ui, toggle, MUTED).clicked() {
                    self.show_password = !self.show_password;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(4.0);
                    if text_button(ui, t.create_account, AMBER).clicked() {
                        // TODO: open your registration screen.
                    }
                    ui.add_space(12.0);
                    if text_button(ui, t.forgot, MUTED).clicked() {
                        // TODO: open your password reset flow.
                    }
                });
            });
        });

        if submit && !busy {
            self.start_login();
        }
    }

    fn start_login(&mut self) {
        let email = self.email.trim();
        let valid_email = email
            .split_once('@')
            .is_some_and(|(user, domain)| !user.is_empty() && domain.contains('.'));

        self.error = if !valid_email {
            Some(LoginError::BadEmail)
        } else if self.password.is_empty() {
            Some(LoginError::NoPassword)
        } else {
            self.pending_since = Some(Instant::now());
            None
        };
    }

    /// Simulates a network request. Replace with a call to your auth backend,
    /// run on a worker thread so the UI never blocks.
    fn poll_login(&mut self) {
        let Some(since) = self.pending_since else {
            return;
        };
        if since.elapsed() < Duration::from_millis(1200) {
            return;
        }

        self.pending_since = None;
        // Demo account available in development and release builds.
        if self.email.trim() == "test@test.com" && self.password == "test" {
            self.library = library::Library::restore();
            self.signed_in = true;
        } else {
            self.error = Some(LoginError::WrongLogin);
        }
        self.password.clear();
    }
}

/// A soft round light. Color with zero alpha makes egui add the light on top.
fn glow(painter: &Painter, center: Pos2, radius: f32, strength: f32) {
    const SEGMENTS: u32 = 48;
    let strength = strength.clamp(0.0, 255.0);
    let color = Color32::from_rgba_premultiplied(
        strength as u8,
        (strength * 0.62) as u8,
        (strength * 0.25) as u8,
        0,
    );

    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, color);
    for i in 0..SEGMENTS {
        let angle = i as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
        mesh.colored_vertex(center + Vec2::angled(angle) * radius, Color32::TRANSPARENT);
    }
    for i in 0..SEGMENTS {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % SEGMENTS);
    }
    painter.add(Shape::mesh(mesh));
}

fn vertical_gradient(rect: Rect, top: Color32, bottom: Color32) -> Shape {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    Shape::mesh(mesh)
}

fn enter_pressed(ui: &Ui, response: &egui::Response) -> bool {
    response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}

fn text_button(ui: &mut Ui, text: &str, color: Color32) -> egui::Response {
    ui.add(
        Label::new(RichText::new(text).color(color))
            .selectable(false)
            .sense(Sense::click()),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

fn primary_button(ui: &mut Ui, text: &str) -> bool {
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        for (state, fill) in [
            (&mut widgets.inactive, AMBER),
            (&mut widgets.hovered, AMBER_HOVER),
            (&mut widgets.active, AMBER_HOVER),
        ] {
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::NONE;
        }

        ui.add_sized(
            [BUTTON_WIDTH, FIELD_HEIGHT],
            Button::new(RichText::new(text).font(book(15.0)).color(DARK)),
        )
        .on_hover_cursor(CursorIcon::PointingHand)
        .clicked()
    })
    .inner
}
