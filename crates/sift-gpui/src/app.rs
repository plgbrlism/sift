#![cfg(target_os = "linux")]

use gpui_kit::component::Theme;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, Context, Entity, FontWeight, ImageCache, ImageCacheError,
    ImageCacheItem, IntoElement, ObjectFit, ParentElement, PathPromptOptions, Render, RenderImage,
    Resource, SharedString, Styled, TitlebarOptions, Window, WindowBounds, WindowOptions, div,
    hash, img, px, rgb, size, uniform_list,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use sift_gpui::design::{
    APP_BAR_HEIGHT, BACKGROUND, DIVIDER, ERROR, GRID_GAP, GRID_PADDING, MUTED_TEXT, ON_BACKGROUND,
    ON_PRIMARY, ON_PRIMARY_LIGHT, ON_SURFACE, PRIMARY, PRIMARY_VARIANT, RADIUS, ROW_HEIGHT,
    SURFACE, SURFACE_VARIANT, TAB_HEIGHT, THUMB_PLACEHOLDER, TILE_HEIGHT,
};
use sift_gpui::library::{
    DEFAULT_LIMIT, Library, MediaFilter, MediaItem, filtered_indices, grid_columns, grid_rows,
    scan_media,
};

const IMAGE_CACHE_ITEMS: usize = 48;

struct LruImageCache {
    max_items: usize,
    usages: Vec<u64>,
    cache: HashMap<u64, ImageCacheItem>,
}

impl LruImageCache {
    fn new(max_items: usize, cx: &mut Context<Self>) -> Self {
        cx.on_release(|this, cx| {
            for (_, item) in std::mem::take(&mut this.cache) {
                if let Some(Ok(image)) = item.get() {
                    cx.drop_image(image, None);
                }
            }
        })
        .detach();
        Self {
            max_items,
            usages: Vec::with_capacity(max_items),
            cache: HashMap::with_capacity(max_items),
        }
    }
}

impl ImageCache for LruImageCache {
    fn load(
        &mut self,
        resource: &Resource,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        let key = hash(resource);
        if let Some(item) = self.cache.get_mut(&key) {
            if let Some(index) = self.usages.iter().position(|usage| *usage == key) {
                self.usages.remove(index);
            }
            self.usages.insert(0, key);
            return item.use_image(window);
        }
        if self.usages.len() >= self.max_items {
            let oldest = self.usages.pop().unwrap_or_default();
            if let Some(image) = self.cache.remove(&oldest)
                && let Some(Ok(image)) = image.get()
            {
                cx.drop_image(image, Some(window));
            }
        }
        let item = ImageCacheItem::new(resource, cx);
        let result = item.use_image(window);
        self.cache.insert(key, item);
        self.usages.insert(0, key);
        result
    }
}

pub fn install_md2_theme(cx: &mut App) {
    Theme::update(cx, |theme| {
        theme.font_family = "Roboto".into();
        theme.font_size = px(14.);
        theme.radius = px(RADIUS);
        theme.radius_lg = px(RADIUS);
        theme.focus_ring = false;
        theme.colors.primary = rgb(PRIMARY).into();
        theme.colors.primary_active = rgb(PRIMARY_VARIANT).into();
        theme.colors.primary_hover = rgb(PRIMARY_VARIANT).into();
        theme.colors.primary_foreground = rgb(ON_PRIMARY).into();
        theme.colors.secondary = rgb(0x03DAC6).into();
        theme.colors.secondary_active = rgb(0x018786).into();
        theme.colors.secondary_hover = rgb(0x018786).into();
        theme.colors.secondary_foreground = rgb(0x000000).into();
        theme.colors.background = rgb(BACKGROUND).into();
        theme.colors.foreground = rgb(ON_BACKGROUND).into();
        theme.colors.border = rgb(DIVIDER).into();
        theme.colors.muted = rgb(SURFACE_VARIANT).into();
        theme.colors.muted_foreground = rgb(MUTED_TEXT).into();
        theme.colors.accent = rgb(PRIMARY).into();
        theme.colors.accent_foreground = rgb(ON_PRIMARY).into();
        theme.colors.danger = rgb(ERROR).into();
        theme.colors.danger_active = rgb(ERROR).into();
        theme.colors.danger_hover = rgb(ERROR).into();
        theme.colors.danger_foreground = rgb(0xFFFFFF).into();
        theme.colors.ring = rgb(PRIMARY).into();
        theme.colors.caret = rgb(PRIMARY).into();
        theme.colors.popover = rgb(SURFACE).into();
        theme.colors.popover_foreground = rgb(ON_SURFACE).into();
        theme.colors.list = rgb(SURFACE).into();
        theme.colors.list_hover = rgb(SURFACE_VARIANT).into();
        theme.colors.list_active = rgb(SURFACE_VARIANT).into();
        theme.colors.input = rgb(DIVIDER).into();
    });
}

pub struct GalleryApp {
    root: PathBuf,
    items: Rc<Vec<MediaItem>>,
    total_found: usize,
    filter: MediaFilter,
    filtered: Rc<Vec<usize>>,
    selected: Option<usize>,
    error: Option<String>,
    cache: Entity<LruImageCache>,
}

impl GalleryApp {
    pub fn new(library: Library, cx: &mut Context<Self>) -> Self {
        let filtered = Rc::new(filtered_indices(&library.items, MediaFilter::All));
        let cache = cx.new(|cx| LruImageCache::new(IMAGE_CACHE_ITEMS, cx));
        Self {
            root: library.root,
            items: Rc::new(library.items),
            total_found: library.total_found,
            filter: MediaFilter::All,
            filtered,
            selected: None,
            error: None,
            cache,
        }
    }

    fn set_filter(&mut self, filter: MediaFilter, cx: &mut Context<Self>) {
        if self.filter == filter {
            return;
        }
        self.filter = filter;
        self.filtered = Rc::new(filtered_indices(&self.items, filter));
        cx.notify();
    }

    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.selected != Some(index) {
            self.selected = Some(index);
            cx.notify();
        }
    }

    fn apply_library(&mut self, library: Library) {
        self.total_found = library.total_found;
        self.items = Rc::new(library.items);
        self.filtered = Rc::new(filtered_indices(&self.items, self.filter));
        self.selected = None;
    }

    fn reload(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        match scan_media(&self.root, DEFAULT_LIMIT) {
            Ok(library) => {
                self.apply_library(library);
                self.error = None;
            }
            Err(err) => self.error = Some(err),
        }
        cx.notify();
    }

    fn open_picker(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose a photo folder".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = receiver.await
                && let Some(root) = paths.pop()
            {
                let _ = this.update(cx, |app, cx| {
                    app.root = root;
                    match scan_media(&app.root, DEFAULT_LIMIT) {
                        Ok(library) => {
                            app.apply_library(library);
                            app.error = None;
                        }
                        Err(err) => app.error = Some(err),
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn render_app_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .h(px(APP_BAR_HEIGHT))
            .w_full()
            .px(px(GRID_PADDING))
            .flex()
            .items_center()
            .justify_between()
            .bg(rgb(PRIMARY))
            .shadow_md()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .size(px(36.))
                            .rounded(px(18.))
                            .bg(rgb(PRIMARY_VARIANT))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(18.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(ON_PRIMARY))
                            .child("s"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(20.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(ON_PRIMARY))
                                    .child("sift gallery"),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(ON_PRIMARY_LIGHT))
                                    .child("Material Design 2 · Linux Wayland"),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .px(px(10.))
                            .py(px(4.))
                            .rounded(px(12.))
                            .bg(rgb(PRIMARY_VARIANT))
                            .text_size(px(10.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(ON_PRIMARY))
                            .child("MD2"),
                    )
                    .child(
                        div()
                            .id("open-folder")
                            .px(px(12.))
                            .py(px(8.))
                            .rounded(px(RADIUS))
                            .border_1()
                            .border_color(rgb(ON_PRIMARY_LIGHT))
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(ON_PRIMARY))
                            .cursor_pointer()
                            .hover(|style| style.bg(rgb(PRIMARY_VARIANT)))
                            .on_click(cx.listener(Self::open_picker))
                            .child("OPEN FOLDER"),
                    )
                    .child(
                        div()
                            .id("reload")
                            .px(px(12.))
                            .py(px(8.))
                            .rounded(px(RADIUS))
                            .bg(rgb(ON_PRIMARY))
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(PRIMARY))
                            .cursor_pointer()
                            .hover(|style| style.bg(rgb(SURFACE_VARIANT)))
                            .on_click(cx.listener(Self::reload))
                            .child("RELOAD"),
                    ),
            )
    }

    fn render_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .h(px(TAB_HEIGHT))
            .w_full()
            .px(px(GRID_PADDING))
            .flex()
            .items_end()
            .gap(px(4.))
            .bg(rgb(SURFACE))
            .border_b_1()
            .border_color(rgb(DIVIDER))
            .children(
                MediaFilter::ALL
                    .into_iter()
                    .enumerate()
                    .map(|(tab_idx, filter)| {
                        let active = self.filter == filter;
                        div()
                            .id(("tab", tab_idx))
                            .h_full()
                            .px(px(16.))
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .border_b_2()
                            .when(active, |tab| tab.border_color(rgb(PRIMARY)))
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if active {
                                rgb(PRIMARY)
                            } else {
                                rgb(MUTED_TEXT)
                            })
                            .hover(|style| style.bg(rgb(SURFACE_VARIANT)))
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.set_filter(filter, cx)),
                            )
                            .child(filter.label())
                    }),
            )
    }

    fn render_summary(&self, columns: usize) -> impl IntoElement {
        let shown = self.filtered.len();
        let loaded = self.items.len();
        let rows = grid_rows(shown, columns);
        let metric = |label: &'static str, value: String| {
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .min_w(px(96.))
                .child(
                    div()
                        .text_size(px(11.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(MUTED_TEXT))
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(18.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(ON_SURFACE))
                        .child(value),
                )
        };
        div().px(px(GRID_PADDING)).pt(px(16.)).pb(px(8.)).child(
            div()
                .w_full()
                .bg(rgb(SURFACE))
                .rounded(px(RADIUS))
                .shadow_md()
                .px(px(20.))
                .py(px(14.))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(28.))
                        .child(metric("LOADED", loaded.to_string()))
                        .child(metric("SHOWN", shown.to_string()))
                        .child(metric("FOUND", self.total_found.to_string()))
                        .child(metric(
                            "VIRTUAL GRID",
                            format!("{columns} cols · {rows} rows"),
                        )),
                )
                .child(
                    div()
                        .px(px(12.))
                        .py(px(6.))
                        .rounded(px(16.))
                        .bg(rgb(0xEDE7F6))
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(PRIMARY_VARIANT))
                        .child("Material 2"),
                ),
        )
    }

    fn render_empty(&self) -> impl IntoElement {
        div()
            .flex_1()
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .max_w(px(520.))
                    .bg(rgb(SURFACE))
                    .rounded(px(RADIUS))
                    .shadow_md()
                    .px(px(24.))
                    .py(px(22.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(18.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(ON_SURFACE))
                            .child("No supported images found"),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(rgb(MUTED_TEXT))
                            .child(format!("Folder: {}", self.root.display())),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(MUTED_TEXT))
                            .child("Run sift-gpui /path/to/photos or use OPEN FOLDER."),
                    ),
            )
    }

    fn render_status_bar(&self, columns: usize) -> impl IntoElement {
        let detail = match self.selected {
            Some(index) => self
                .items
                .get(index)
                .map(|item| item.path.display().to_string())
                .unwrap_or_default(),
            None => format!("Folder: {}", self.root.display()),
        };
        div()
            .h(px(36.))
            .w_full()
            .px(px(GRID_PADDING))
            .flex()
            .items_center()
            .justify_between()
            .bg(rgb(SURFACE))
            .border_t_1()
            .border_color(rgb(DIVIDER))
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .pr(px(16.))
                    .text_size(px(12.))
                    .text_color(rgb(MUTED_TEXT))
                    .child(detail),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(PRIMARY))
                    .child(format!("{} items · {} cols", self.filtered.len(), columns)),
            )
    }
}

fn render_tile(
    item: MediaItem,
    index: usize,
    cache: Entity<LruImageCache>,
    selected: bool,
    view: Entity<GalleryApp>,
) -> impl IntoElement {
    let extension = SharedString::from(item.ext.to_ascii_uppercase());
    let name = SharedString::from(item.name);
    let border_color = if selected { rgb(PRIMARY) } else { rgb(SURFACE) };
    div()
        .id(("tile", index))
        .flex_1()
        .h(px(TILE_HEIGHT - 12.))
        .flex()
        .flex_col()
        .bg(rgb(SURFACE))
        .rounded(px(RADIUS))
        .border_2()
        .border_color(border_color)
        .shadow_sm()
        .overflow_hidden()
        .cursor_pointer()
        .hover(|style| style.shadow_md().bg(rgb(SURFACE_VARIANT)))
        .on_click(move |_, _, cx| {
            view.update(cx, |this, cx| this.select(index, cx));
        })
        .child(
            div()
                .flex_1()
                .w_full()
                .overflow_hidden()
                .bg(rgb(THUMB_PLACEHOLDER))
                .child(
                    img(item.path)
                        .image_cache(&cache)
                        .size_full()
                        .object_fit(ObjectFit::Cover),
                ),
        )
        .child(
            div()
                .h(px(28.))
                .px(px(8.))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.))
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .text_size(px(11.))
                        .text_color(rgb(ON_SURFACE))
                        .child(name),
                )
                .child(
                    div()
                        .text_size(px(9.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(MUTED_TEXT))
                        .child(extension),
                ),
        )
}

impl Render for GalleryApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport_width = window.viewport_size().width.as_f32();
        let columns = grid_columns(viewport_width);
        let rows = grid_rows(self.filtered.len(), columns);
        let view = cx.entity();
        let items = self.items.clone();
        let filtered = self.filtered.clone();
        let cache = self.cache.clone();
        let selected = self.selected;

        let mut layout = div()
            .size_full()
            .flex()
            .flex_col()
            .font_family("Roboto")
            .bg(rgb(BACKGROUND))
            .text_color(rgb(ON_BACKGROUND))
            .child(self.render_app_bar(cx))
            .child(self.render_tabs(cx));
        if let Some(err) = &self.error {
            layout = layout.child(
                div()
                    .mx(px(GRID_PADDING))
                    .mt(px(12.))
                    .px(px(14.))
                    .py(px(10.))
                    .rounded(px(RADIUS))
                    .bg(rgb(0xFFEBEE))
                    .text_size(px(13.))
                    .text_color(rgb(ERROR))
                    .child(err.clone()),
            );
        }
        layout = layout.child(self.render_summary(columns));
        if rows == 0 {
            layout = layout.child(self.render_empty());
        } else {
            layout = layout.child(
                div().flex_1().min_h(px(0.)).w_full().child(
                    uniform_list("media-grid", rows, move |range, _window, _cx| {
                        range
                            .map(|row_index| {
                                let mut cells: Vec<AnyElement> = Vec::with_capacity(columns);
                                for column in 0..columns {
                                    let position = row_index * columns + column;
                                    if let Some(&item_index) = filtered.get(position) {
                                        if let Some(item) = items.get(item_index) {
                                            cells.push(
                                                div()
                                                    .flex_1()
                                                    .h_full()
                                                    .child(render_tile(
                                                        item.clone(),
                                                        item_index,
                                                        cache.clone(),
                                                        selected == Some(item_index),
                                                        view.clone(),
                                                    ))
                                                    .into_any_element(),
                                            );
                                        }
                                    } else {
                                        cells.push(div().flex_1().into_any_element());
                                    }
                                }
                                div()
                                    .h(px(ROW_HEIGHT))
                                    .w_full()
                                    .flex()
                                    .gap(px(GRID_GAP))
                                    .px(px(GRID_PADDING))
                                    .pb(px(12.))
                                    .children(cells)
                                    .into_any_element()
                            })
                            .collect()
                    })
                    .h_full()
                    .w_full(),
                ),
            );
        }
        layout.child(self.render_status_bar(columns))
    }
}

pub fn run(root: PathBuf, limit: usize) -> Result<(), String> {
    let library = scan_media(&root, limit)?;
    eprintln!(
        "sift-gpui: loaded {} of {} images from {} (Material Design 2, virtualized grid)",
        library.items.len(),
        library.total_found,
        library.root.display()
    );
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            install_md2_theme(cx);
            let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("sift gallery · Material Design 2".into()),
                    ..Default::default()
                }),
                app_id: Some("sift-gpui".into()),
                window_min_size: Some(size(px(640.), px(480.))),
                ..Default::default()
            };
            let library = library.clone();
            gpui_kit::open_window(options, cx, move |_window, cx| {
                cx.new(|cx| GalleryApp::new(library.clone(), cx))
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });
    Ok(())
}
