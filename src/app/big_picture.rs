//! The picture over the whole window.

use std::rc::Rc;

use slint::ComponentHandle;

use super::{App, Big, details, items, model};
use crate::collection::Collection;
use crate::format::number;

/// How many items the strip at the bottom shows.
const STRIP: usize = 30;

pub fn connect(app: &Rc<App>) {
    let big = app.window.global::<Big>();
    let this = app.clone();
    big.on_step(move |by| step(&this, by));
    let this = app.clone();
    app.window.on_big_changed(move || {
        details::show(&this);
        items::show_selected(&this);
    });
}

/// The items you go through: all versions of a train, or else the items that
/// were found.
fn around(app: &App, collection: &Collection, position: usize) -> Vec<usize> {
    let versions = collection.versions(position);
    if !versions.is_empty() {
        return versions.to_vec();
    }
    let found = app.found.borrow();
    let represent = |group: &Vec<usize>| {
        if group.contains(&position) {
            position
        } else {
            group[0]
        }
    };
    found.iter().map(represent).collect()
}

fn step(app: &Rc<App>, by: i32) {
    let (Some(collection), Some(position)) = (app.collection(), app.selected.get()) else {
        return;
    };
    let around = around(app, &collection, position);
    if around.is_empty() {
        return;
    }
    let at = around
        .iter()
        .position(|&item| item == position)
        .unwrap_or(0) as i32;
    let new = (at + by).rem_euclid(around.len() as i32);
    details::select(app, around[new as usize]);
}

pub fn show(app: &App, collection: &Collection, position: usize) {
    if !app.window.get_big_open() {
        return;
    }
    let big = app.window.global::<Big>();
    let item = collection.item(position);
    let around = around(app, collection, position);
    let at = around.iter().position(|&other| other == position);
    let mut place: Vec<String> = Vec::new();
    if let Some(at) = at {
        let (now, all) = (number(at + 1), number(around.len()));
        place.push(match collection.versions(position).is_empty() {
            true => format!("{now} of {all}"),
            false => format!("Version {now} of {all} of {}", item.family),
        });
    }
    let facts = [&item.kind, &item.country, &item.period];
    place.extend(facts.into_iter().filter(|fact| !fact.is_empty()).cloned());
    big.set_place(place.join(", ").into());

    let at = at.unwrap_or(0);
    let first = at.saturating_sub(STRIP / 2 - 1);
    let strip = around.iter().skip(first).take(STRIP);
    let version = |&other: &usize| {
        let name = &collection.item(other).name;
        details::film_version(app, collection, other, position, name)
    };
    big.set_around(model(strip.map(version).collect()));
    big.set_around_at((at - first) as i32);
}
