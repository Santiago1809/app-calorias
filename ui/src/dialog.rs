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

#[cfg(test)]
mod tests {
    use super::*;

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
