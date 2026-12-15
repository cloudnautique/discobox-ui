use super::*;

/// Every accessibility item of a laid-out frame, with its rectangle.
fn items(rt: &Runtime<State>) -> Vec<serde_json::Value> {
    serde_json::from_str(&rt.a11y_json()).unwrap()
}

fn rect(i: &serde_json::Value) -> [f32; 4] {
    let r = i["r"].as_array().unwrap_or_else(|| panic!("no rectangle in {i}"));
    std::array::from_fn(|n| r[n].as_f64().unwrap() as f32)
}

/// The ids of the pool's box rows with at least `part` of their height in view: not clipped by
/// the list or the window.
fn pool_rows_in_view(rt: &Runtime<State>, part: f32) -> Vec<String> {
    rt.elements()
        .into_iter()
        .filter_map(|e| {
            let id = e.key.as_deref()?.strip_prefix("pool-box-")?;
            (id != "list" && e.visible[3] > 0.0 && e.visible[3] >= e.rect[3] * part - 0.5).then(|| id.to_owned())
        })
        .collect()
}

fn visible_pool_rows(rt: &Runtime<State>) -> Vec<String> {
    pool_rows_in_view(rt, 1.0)
}

/// What a crowded sheet shows besides its boxes: a plain pool, a pool with warnings, a storage
/// walk and an unplaced box, and that pool again with a read error and a notice.
#[derive(Clone, Copy)]
enum Header {
    Plain,
    Warnings,
    ErrorAndNotice,
}

fn crowded_runtime(height: f32, header: Header) -> Runtime<State> {
    let mut s = pool_sheet(false);
    let (pools, boxes) = match header {
        Header::Plain => crate::features::pool_resources::crowded_pool(),
        _ => crate::features::pool_resources::crowded_pool_with_warnings(),
    };
    s.answer_pool_read(pools, boxes);
    if let Header::ErrorAndNotice = header {
        let r = s.pool_resources.as_mut().unwrap();
        r.error =
            Some("The pool agent answered 502 while reading stored reports. Try Refresh again in a minute.".into());
        r.notice = Some("2 boxes stopped.".into());
    }
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, height), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(0.25);
    assert!(rt.state.psycho.script.error().is_none(), "{:?}", rt.state.psycho.script.error());
    rt
}

/// A pool with more boxes than fit must still let the user see every one: rows scroll within the
/// list (the controls and the footer stay in the window), and a note says there are more.
#[test]
fn the_pool_list_shows_a_cue_and_reaches_every_box_at_any_window_height() {
    for header in [Header::Plain, Header::Warnings, Header::ErrorAndNotice] {
        for height in [850.0, 700.0, 650.0, 560.0] {
            let at = format!("{height} px, header {}", header as u8);
            let mut rt = crowded_runtime(height, header);
            let all = items(&rt);
            let close = all.iter().find(|i| i["t"] == "Close").unwrap();
            let [_, y, _, h] = rect(close);
            assert!(y + h <= height, "{at}: the footer is below the window: {close}");
            let heading =
                all.iter().find(|i| i["t"].as_str().is_some_and(|t| t.starts_with("Boxes in this pool"))).unwrap();
            assert_eq!(heading["t"], "Boxes in this pool · 10", "{at}");

            // The note tells the truth: it never claims more rows in view than there are, and
            // it is there whenever a row is out of view.
            let first = visible_pool_rows(&rt);
            let note = all
                .iter()
                .filter_map(|i| i["t"].as_str())
                .find(|t| t.starts_with("Showing ") || t.contains("boxes in this pool."));
            let by_list = note.is_some_and(|n| n.starts_with("Showing "));
            match note {
                Some(n) if by_list => {
                    let shown: usize = n.split_whitespace().nth(1).unwrap().parse().unwrap();
                    assert!(shown >= 2 && n.contains("of 10"), "{at}: {n}");
                    assert_eq!(first.len(), shown, "{at}: the note says {shown} but {first:?} are in view");
                }
                Some(n) => assert!(first.len() < 10 && n.starts_with("10 boxes"), "{at}: {n}, {first:?}"),
                None => assert_eq!(first.len(), 10, "{at}: only {first:?} are in view and no note says more"),
            }

            // Scroll with the wheel until the end: every box comes into view on the way. The
            // list scrolls itself when it has a note of its own, else the whole sheet does.
            let mut seen: std::collections::BTreeSet<String> = first.into_iter().collect();
            let (x, y) = rt.find(if by_list { "pool-box-list" } else { "pool-sort" }).unwrap();
            for _ in 0..40 {
                rt.wheel(x, y, -60.0);
                for _ in 0..60 {
                    rt.frame(1.0 / 60.0);
                }
                seen.extend(pool_rows_in_view(&rt, 0.5));
                // Every box is reachable: no need to scroll (and draw 60 frames per step) further.
                if seen.len() == 10 {
                    break;
                }
            }
            assert_eq!(seen.len(), 10, "{at}: only {seen:?} were reachable");
        }
    }
}
