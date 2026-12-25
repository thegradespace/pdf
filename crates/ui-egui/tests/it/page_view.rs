//! The app window at desktop size shows a document's pages: a debug-build assert on the first
//! frame is invisible to a component trial, so the whole app runs here.

use egui_kittest::Harness;

#[test]
fn a_document_tab_shows_its_pages_for_a_few_frames() {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "pages.pdf", None, crate::support::fixtures::pdf_pages(2)).unwrap();
            app
        }
    });
    crate::support::settle(&mut h);
    h.run_steps(5);
    assert!(!h.state().views[0].visible_page_rects().is_empty(), "the pages are placed on screen");
}

/// The bar beside the pages is a thin line at rest, wider under the pointer, and a drag on it scrolls.
#[test]
fn the_page_scroll_bar_is_slim_and_widens_under_the_pointer() {
    use egui::{Event, PointerButton, Rect, Shape};
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "pages.pdf", None, crate::support::fixtures::pdf_pages(12)).unwrap();
        app
    });
    crate::support::settle(&mut h);
    h.run_steps(20);
    fn line(shapes: &[egui::epaint::ClippedShape], width: f32) -> Option<Rect> {
        // The bar is one shape of two: its track, then its line.
        shapes.iter().find_map(|clipped| match &clipped.shape {
            Shape::Vec(parts) => match parts.as_slice() {
                [Shape::Rect(_), Shape::Rect(r), ..] if (r.rect.width() - width).abs() < 0.1 && r.rect.height() > 12.0 => Some(r.rect),
                _ => None,
            },
            _ => None,
        })
    }
    let at_rest = line(&h.output().shapes, 6.0).expect("a thin line at rest");
    fn top(h: &Harness<'_, pdfcraft_ui_egui::PdfCraftApp>) -> Option<egui::Pos2> {
        h.state().views[0].visible_page_rects().first().map(|(_, r)| r.min)
    }
    let before = top(&h);
    let grab = at_rest.center();
    h.event(Event::PointerMoved(grab));
    h.run_steps(20);
    assert!(line(&h.output().shapes, 10.0).is_some(), "wider under the pointer");
    let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
    h.event(button(grab, true));
    h.run_steps(2);
    let to = grab + egui::vec2(0.0, 90.0);
    h.event(Event::PointerMoved(to));
    h.run_steps(4);
    let dragged = line(&h.output().shapes, 10.0).expect("the line while dragged");
    assert!((dragged.center().y - to.y).abs() < 4.0, "it stays under the pointer: {dragged:?}");
    assert_ne!(top(&h), before, "the drag scrolls the pages");
    h.event(button(to, false));
    h.event(Event::PointerMoved(egui::pos2(600.0, 500.0)));
    h.run_steps(30);
    assert!(line(&h.output().shapes, 6.0).is_some(), "thin again");
}
