//! Diálogo de confirmación reutilizable (S17). T38 lo reutiliza tal cual.
//!
//! En 0.4.2 solo lo usa el dictado (apagado por defecto), así que el módulo
//! se declara en `main.rs` con `cfg(any(test, feature = "dictation"))` para no
//! dejar código muerto; el archivo queda listo para la navegación de T38:
//! al usarlo allí, quitar ese `cfg` y dejarlo compilado siempre.
//!
//! Uso: mantener un `RwSignal<Option<ConfirmDialogCopy>>` (Some = abierto) y
//! renderizar `<ConfirmDialog request=... on_safe=... on_danger=... />` como
//! hermano del contenido de la pantalla dentro de `<main>`.

use leptos::html;
use leptos::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::JsCast;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfirmDialogCopy {
    pub title: String,
    pub body: String,
    pub safe_label: String,
    pub danger_label: String,
}

impl ConfirmDialogCopy {
    pub fn new(
        title: impl Into<String>,
        body: impl Into<String>,
        safe_label: impl Into<String>,
        danger_label: impl Into<String>,
    ) -> Self {
        Self {
            title: title.into(),
            body: body.into(),
            safe_label: safe_label.into(),
            danger_label: danger_label.into(),
        }
    }
}

fn focus_element(el: &web_sys::Element) -> bool {
    if let Some(html) = el.dyn_ref::<web_sys::HtmlElement>() {
        let _ = html.focus();
        return true;
    }
    false
}

fn focus_main_heading() {
    if let Some(doc) = web_sys::window().and_then(|w| w.document())
        && let Ok(Some(el)) = doc.query_selector("main h1")
    {
        focus_element(&el);
    }
}

#[component]
pub fn ConfirmDialog(
    request: RwSignal<Option<ConfirmDialogCopy>>,
    on_safe: Callback<()>,
    on_danger: Callback<()>,
) -> impl IntoView {
    let dialog_ref = NodeRef::<html::Div>::new();
    let safe_ref = NodeRef::<html::Button>::new();
    let danger_ref = NodeRef::<html::Button>::new();
    let opener: Rc<RefCell<Option<web_sys::Element>>> = Rc::new(RefCell::new(None));
    let background: Rc<RefCell<Vec<web_sys::Element>>> = Rc::new(RefCell::new(Vec::new()));
    let was_open = Rc::new(Cell::new(false));

    let close_safe = move || {
        request.set(None);
        on_safe.run(());
    };
    let close_safe_click = close_safe;
    let close_safe_escape = close_safe;
    let close_safe_backdrop = close_safe;
    let close_danger = move || {
        request.set(None);
        on_danger.run(());
    };

    // Marca el fondo como inerte/oculto mientras el diálogo está abierto.
    // Al cerrar usa la lista guardada porque el nodo del diálogo ya se desmontó.
    let set_background = move |open: bool| {
        if open {
            let Some(dialog) = dialog_ref.get_untracked() else {
                return;
            };
            let Some(parent) = dialog.parent_element() else {
                return;
            };
            let mut saved = background.borrow_mut();
            saved.clear();
            let children = parent.children();
            for i in 0..children.length() {
                let Some(child) = children.item(i) else {
                    continue;
                };
                let class = child.get_attribute("class").unwrap_or_default();
                if class.split_whitespace().any(|c| c == "dialog" || c == "dialog-backdrop") {
                    continue;
                }
                if child.id() == "live-region" {
                    continue;
                }
                let _ = child.set_attribute("aria-hidden", "true");
                let _ = child.set_attribute("inert", "");
                saved.push(child);
            }
        } else {
            let saved = std::mem::take(&mut *background.borrow_mut());
            for child in saved {
                let _ = child.remove_attribute("aria-hidden");
                let _ = child.remove_attribute("inert");
            }
        }
    };

    Effect::new(move |_| {
        let open = request.get().is_some();
        if open != was_open.get() {
            was_open.set(open);
            if open {
                if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
                    *opener.borrow_mut() = doc.active_element();
                }
                set_background(true);
                wasm_bindgen_futures::spawn_local(async move {
                    crate::sleep_ms(0).await;
                    if let Some(button) = safe_ref.get_untracked() {
                        let _ = button.focus();
                    }
                });
            } else {
                set_background(false);
                let saved = opener.borrow_mut().take();
                match saved {
                    Some(el) => {
                        if !focus_element(&el) {
                            focus_main_heading();
                        }
                    }
                    None => focus_main_heading(),
                }
            }
        }
    });

    let on_keydown = move |ev: web_sys::KeyboardEvent| {
        if request.get_untracked().is_none() {
            return;
        }
        let key_name = ev.key();
        if key_name == "Escape" {
            ev.prevent_default();
            close_safe_escape();
            return;
        }
        if key_name == "Tab" {
            let active = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.active_element());
            let safe_el = safe_ref
                .get_untracked()
                .map(|b| b.unchecked_into::<web_sys::Element>());
            let danger_el = danger_ref
                .get_untracked()
                .map(|b| b.unchecked_into::<web_sys::Element>());
            let on_safe = safe_el
                .as_ref()
                .zip(active.as_ref())
                .is_some_and(|(s, a)| s == a);
            let on_danger = danger_el
                .as_ref()
                .zip(active.as_ref())
                .is_some_and(|(d, a)| d == a);
            if ev.shift_key() {
                if on_safe || !on_danger {
                    ev.prevent_default();
                    if let Some(button) = danger_ref.get_untracked() {
                        let _ = button.focus();
                    }
                }
            } else if on_danger || !on_safe {
                ev.prevent_default();
                if let Some(button) = safe_ref.get_untracked() {
                    let _ = button.focus();
                }
            }
        }
    };

    view! {
        {move || request.get().map(|copy| view! {
            <div class="dialog-backdrop" role="presentation" on:click=move |_| close_safe_backdrop()></div>
            <div
                class="dialog"
                role="alertdialog"
                aria-modal="true"
                aria-labelledby="confirm-dialog-title"
                aria-describedby="confirm-dialog-body"
                tabindex="-1"
                node_ref=dialog_ref
                on:keydown=on_keydown
            >
                <h2 id="confirm-dialog-title">{copy.title}</h2>
                <p id="confirm-dialog-body">{copy.body}</p>
                <div class="dialog-actions">
                    <button
                        type="button"
                        class="btn btn-primary"
                        node_ref=safe_ref
                        on:click=move |_| close_safe_click()
                    >{copy.safe_label}</button>
                    <button
                        type="button"
                        class="btn btn-danger-outline"
                        node_ref=danger_ref
                        on:click=move |_| close_danger()
                    >{copy.danger_label}</button>
                </div>
            </div>
        })}
    }
}

/// Copy for the S40 "add another food" method chooser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddFoodDialogCopy {
    pub show_dictate: bool,
}

impl AddFoodDialogCopy {
    pub fn new(show_dictate: bool) -> Self {
        Self { show_dictate }
    }
}

fn dialog_background_set(
    dialog: Option<web_sys::Element>,
    background: &Rc<RefCell<Vec<web_sys::Element>>>,
    open: bool,
) {
    if open {
        let Some(dialog) = dialog else {
            return;
        };
        let Some(parent) = dialog.parent_element() else {
            return;
        };
        let mut saved = background.borrow_mut();
        saved.clear();
        let children = parent.children();
        for i in 0..children.length() {
            let Some(child) = children.item(i) else {
                continue;
            };
            let class = child.get_attribute("class").unwrap_or_default();
            if class.split_whitespace().any(|c| c == "dialog" || c == "dialog-backdrop") {
                continue;
            }
            if child.id() == "live-region" {
                continue;
            }
            let _ = child.set_attribute("aria-hidden", "true");
            let _ = child.set_attribute("inert", "");
            saved.push(child);
        }
    } else {
        let saved = std::mem::take(&mut *background.borrow_mut());
        for child in saved {
            let _ = child.remove_attribute("aria-hidden");
            let _ = child.remove_attribute("inert");
        }
    }
}

#[component]
pub fn AddFoodDialog(
    request: RwSignal<Option<AddFoodDialogCopy>>,
    on_photo: Callback<()>,
    on_gallery: Callback<()>,
    on_text: Callback<()>,
    on_dictate: Callback<()>,
    on_scan: Callback<()>,
    on_cancel: Callback<()>,
) -> impl IntoView {
    let dialog_ref = NodeRef::<html::Div>::new();
    let photo_ref = NodeRef::<html::Button>::new();
    let opener: Rc<RefCell<Option<web_sys::Element>>> = Rc::new(RefCell::new(None));
    let background: Rc<RefCell<Vec<web_sys::Element>>> = Rc::new(RefCell::new(Vec::new()));
    let was_open = Rc::new(Cell::new(false));

    let cancel = move || {
        request.set(None);
        on_cancel.run(());
    };
    let cancel_escape = cancel;
    let cancel_backdrop = cancel;

    Effect::new(move |_| {
        let open = request.get().is_some();
        if open != was_open.get() {
            was_open.set(open);
            if open {
                if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
                    *opener.borrow_mut() = doc.active_element();
                }
                dialog_background_set(
                    dialog_ref.get_untracked().map(|d| d.unchecked_into::<web_sys::Element>()),
                    &background,
                    true,
                );
                wasm_bindgen_futures::spawn_local(async move {
                    crate::sleep_ms(0).await;
                    if let Some(button) = photo_ref.get_untracked() {
                        let _ = button.focus();
                    }
                });
            } else {
                dialog_background_set(None, &background, false);
                let saved = opener.borrow_mut().take();
                match saved {
                    Some(el) => {
                        if !focus_element(&el) {
                            focus_main_heading();
                        }
                    }
                    None => focus_main_heading(),
                }
            }
        }
    });

    let on_keydown = move |ev: web_sys::KeyboardEvent| {
        if request.get_untracked().is_none() {
            return;
        }
        let key_name = ev.key();
        if key_name == "Escape" {
            ev.prevent_default();
            cancel_escape();
            return;
        }
        if key_name != "Tab" {
            return;
        }
        let Some(dialog) = dialog_ref.get_untracked() else {
            return;
        };
        let Ok(element) = dialog.dyn_into::<web_sys::Element>() else {
            return;
        };
        let children = element.children();
        let buttons: Vec<web_sys::Element> = (0..children.length())
            .filter_map(|i| children.item(i))
            .filter(|el| el.dyn_ref::<web_sys::HtmlButtonElement>().is_some())
            .collect();
        let count = buttons.len();
        if count == 0 {
            return;
        }
        let active = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.active_element());
        let current = buttons
            .iter()
            .position(|button| active.as_ref().is_some_and(|a| a == button));
        let next = if ev.shift_key() {
            match current {
                Some(0) | None => count - 1,
                Some(index) => index - 1,
            }
        } else {
            match current {
                Some(index) if index + 1 < count => index + 1,
                _ => 0,
            }
        };
        ev.prevent_default();
        if let Some(button) = buttons.get(next).and_then(|el| el.dyn_ref::<web_sys::HtmlElement>()) {
            let _ = button.focus();
        }
    };

    let choose_photo = move |_| {
        request.set(None);
        on_photo.run(());
    };
    let choose_gallery = move |_| {
        request.set(None);
        on_gallery.run(());
    };
    let choose_text = move |_| {
        request.set(None);
        on_text.run(());
    };
    let choose_dictate = move |_| {
        request.set(None);
        on_dictate.run(());
    };
    let choose_scan = move |_| {
        request.set(None);
        on_scan.run(());
    };

    view! {
        {move || request.get().map(|copy| view! {
            <div class="dialog-backdrop" role="presentation" on:click=move |_| cancel_backdrop()></div>
            <div
                class="dialog dialog-add"
                role="alertdialog"
                aria-modal="true"
                aria-labelledby="add-food-dialog-title"
                aria-describedby="add-food-dialog-body"
                data-dialog-kind="choice"
                tabindex="-1"
                node_ref=dialog_ref
                on:keydown=on_keydown
            >
                <h2 id="add-food-dialog-title">"¿Cómo quieres añadirlo?"</h2>
                <p id="add-food-dialog-body">"Elige el método para sumar otro alimento a esta comida."</p>
                <div class="dialog-actions dialog-methods">
                    <button type="button" class="btn btn-secondary" node_ref=photo_ref on:click=choose_photo>
                        <svg aria-hidden="true" focusable="false"><use href="#i-camera"></use></svg>"Tomar foto"
                    </button>
                    <button type="button" class="btn btn-secondary" on:click=choose_gallery>
                        <svg aria-hidden="true" focusable="false"><use href="#i-gallery"></use></svg>"Elegir de la galería"
                    </button>
                    <button type="button" class="btn btn-secondary" on:click=choose_text>
                        <svg aria-hidden="true" focusable="false"><use href="#i-pencil"></use></svg>"Escribir"
                    </button>
                    {copy.show_dictate.then(|| view! {
                        <button type="button" class="btn btn-secondary" on:click=choose_dictate>
                            <svg aria-hidden="true" focusable="false"><use href="#i-mic"></use></svg>"Dictar"
                        </button>
                    })}
                    <button type="button" class="btn btn-secondary" on:click=choose_scan>
                        <svg aria-hidden="true" focusable="false"><use href="#i-barcode"></use></svg>"Escanear código"
                    </button>
                    <button type="button" class="btn btn-secondary dialog-cancel" on:click=move |_| cancel()>
                        "Cancelar"
                    </button>
                </div>
            </div>
        })}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_food_dialog_copy_controls_dictation_option() {
        assert!(!AddFoodDialogCopy::new(false).show_dictate);
        assert!(AddFoodDialogCopy::new(true).show_dictate);
    }

    #[test]
    fn confirm_dialog_copy_builds_and_component_is_wired() {
        let copy = ConfirmDialogCopy::new("¿Borrar?", "Se pierde la comida.", "Seguir aquí", "Sí, borrar");
        assert_eq!(copy.title, "¿Borrar?");
        assert_eq!(copy.body, "Se pierde la comida.");
        assert_eq!(copy.safe_label, "Seguir aquí");
        assert_eq!(copy.danger_label, "Sí, borrar");
        // Mantiene el componente (y sus ayudantes de foco) referenciados mientras
        // la navegación de T38 no lo use con la feature apagada.
        let _ = ConfirmDialog;
    }
}
