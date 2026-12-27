//! The items, as pictures or as a list, with the search and filters above.

use std::rc::Rc;

use slint::{ComponentHandle, Model, ModelNotify, ModelRc, ModelTracker};

use super::{App, Cell, Items, Row, details, jobs, lists, model, places, side, texts};
use crate::browse::{self, Query, Sort, View};
use crate::collection::Collection;
use crate::format::{self, number};
use crate::library::describe::Section;
use crate::settings::TILE_SIZES;

pub fn connect(app: &Rc<App>) {
    let items = app.window.global::<Items>();
    let this = app.clone();
    items.on_search(move |text| change(&this, |query| query.text = text.to_string()));
    let this = app.clone();
    items.on_pick_country(move |at| {
        let country = chosen(&this, at, |item| &item.country);
        change(&this, |query| query.country = country);
    });
    let this = app.clone();
    items.on_pick_period(move |at| {
        let period = chosen(&this, at, |item| &item.period);
        change(&this, |query| query.period = period);
    });
    let this = app.clone();
    items.on_pick_sort(move |at| change(&this, |query| query.sort = Sort::ALL[at as usize]));
    let this = app.clone();
    items.on_toggle_grouped(move || {
        change(&this, |query| query.grouped = !query.grouped);
        this.settings.borrow_mut().grouped = this.query.borrow().grouped;
        this.save_settings();
    });
    let this = app.clone();
    items.on_show_as_list(move |as_list| {
        this.settings.borrow_mut().as_list = as_list;
        this.save_settings();
        show(&this);
    });
    let this = app.clone();
    items.on_columns_changed(move || {
        // Not right now: Slint is still working out the layout.
        let this = this.clone();
        slint::Timer::single_shot(Default::default(), move || show_rows(&this));
    });
    let this = app.clone();
    items.on_open(move |id| details::select(&this, id as usize));
    let this = app.clone();
    items.on_open_big(move |id| {
        details::select(&this, id as usize);
        this.window.set_big_open(true);
    });
    let this = app.clone();
    items.on_quick(move |id| jobs::install_or_remove(&this, id as usize));
    let this = app.clone();
    items.on_act_on_all(move || {
        let all = this.found.borrow().iter().flatten().copied().collect();
        jobs::install(&this, all);
    });
    let this = app.clone();
    items.on_share(move || lists::share(&this));
    let this = app.clone();
    items.on_delete_list(move || lists::ask_delete(&this));
    let this = app.clone();
    items.on_go_elsewhere(move |at| {
        let text = this.query.borrow().text.clone();
        if let Some((section, _)) = elsewhere(&this).into_iter().nth(at as usize) {
            open_view(&this, View::Section(section), "");
            change(&this, |query| query.text = text);
        }
    });
    let this = app.clone();
    items.on_clear(move || {
        change(&this, |query| {
            let empty = Query::new(query.view.clone());
            *query = Query {
                sort: query.sort,
                grouped: query.grouped,
                ..empty
            };
        });
        side::show(&this);
    });
    let this = app.clone();
    items.on_add_collection(move || places::show_add_collection(&this));
    let this = app.clone();
    items.on_move(move |cells, rows| move_selection(&this, cells, rows));
}

pub fn open_view(app: &Rc<App>, view: View, kind: &str) {
    {
        let mut query = app.query.borrow_mut();
        let new = Query::new(view);
        *query = Query {
            kind: kind.to_string(),
            text: query.text.clone(),
            sort: query.sort,
            grouped: query.grouped,
            ..new
        };
    }
    app.selected.set(None);
    app.photo_at.set(0);
    app.show_all();
    app.window.invoke_scroll_to_top();
}

/// Changes the search or a filter and shows the result.
fn change(app: &Rc<App>, how: impl FnOnce(&mut Query)) {
    how(&mut app.query.borrow_mut());
    show(app);
    app.window.invoke_scroll_to_top();
}

/// The installed items that are in this collection.
pub fn installed_positions(app: &App) -> Vec<usize> {
    let Some(collection) = app.collection() else {
        return Vec::new();
    };
    let installed = app.installed.borrow();
    let wanted = installed.record.wanted.iter();
    wanted
        .filter_map(|id| collection.position_of(id.id))
        .collect()
}

/// Works out which items to show, and shows them.
pub fn show(app: &Rc<App>) {
    let items = app.window.global::<Items>();
    let settings = app.settings.borrow().clone();
    items.set_as_list(settings.as_list);
    items.set_tile_width(TILE_SIZES[settings.tile_size.min(2)]);

    let is_opening = app.opening.borrow().is_some();
    let is_first_scan = app.collection().is_some() && app.scan.borrow().is_first();
    items.set_loading(is_opening || is_first_scan);

    let Some(collection) = app.collection() else {
        *app.found.borrow_mut() = Rc::default();
        items.set_heading("Trains".into());
        items.set_summary("".into());
        items.set_can_clear(false);
        if is_opening {
            show_nothing(app, "Opening your collection", "");
        } else {
            show_nothing(
                app,
                "No collection yet",
                "Point the app to a folder with Trainz addons. Nothing in it is changed.",
            );
        }
        items.set_can_add_collection(!is_opening);
        show_rows(app);
        return;
    };
    items.set_can_add_collection(false);

    let query = app.query.borrow().clone();
    let all = browse::items_of(&collection, &query.view, &installed_positions(app));
    let found = browse::find(&collection, &all, &query);
    let count: usize = found.iter().map(Vec::len).sum();

    items.set_heading(heading(app, &query.view).into());
    items.set_heading_kind(query.kind.as_str().into());
    let summary = summary(app, &query.view, count, found.len());
    items.set_summary(if is_first_scan { "" } else { &summary }.into());
    items.set_query(query.text.as_str().into());
    items.set_sort_at(
        Sort::ALL
            .iter()
            .position(|sort| *sort == query.sort)
            .unwrap_or(0) as i32,
    );
    items.set_can_group(query.view == View::Section(Section::Trains));
    items.set_grouped(query.grouped);
    show_filters(app, &collection, &all, &query);

    let is_list = matches!(query.view, View::List(_));
    items.set_can_share(is_list && !all.is_empty());
    items.set_can_delete_list(is_list && collection.library.read_only.is_none());
    items.set_install_all(
        if is_list {
            install_all_text(app, &collection, &found)
        } else {
            String::new()
        }
        .into(),
    );

    if found.is_empty() {
        show_why_empty(app, &query);
    } else {
        items.set_empty_title("".into());
        // The details are never empty while there is something to show.
        if app.selected.get().is_none() {
            app.selected.set(Some(found[0][0]));
            app.photo_at.set(0);
        }
    }
    *app.found.borrow_mut() = Rc::new(found);
    show_rows(app);
    details::show(app);
}

fn heading(app: &App, view: &View) -> String {
    match view {
        View::Section(section) => browse::section_name(*section).to_string(),
        View::Installed => app.past().to_string(),
        View::List(name) => name.clone(),
    }
}

/// "4,159 trains in 2,572 groups"
fn summary(app: &App, view: &View, count: usize, groups: usize) -> String {
    let word = match view {
        View::Section(Section::Trains) => "train",
        View::Section(Section::Routes) => "route",
        _ => "item",
    };
    let mut text = format::count(count, word);
    if groups < count {
        text += &format!(" in {} groups", number(groups));
    }
    if *view == View::Installed {
        let installed = app.installed.borrow();
        let parts = installed
            .record
            .folders
            .len()
            .saturating_sub(installed.record.wanted.len());
        if parts > 0 {
            text += &format!(" and {}", format::count(parts, "dependency"));
        }
        let elsewhere = installed.record.wanted.len().saturating_sub(count);
        if elsewhere > 0 && !app.query.borrow().has_filters() {
            text += &format!(", {} from another collection", number(elsewhere));
        }
    }
    text
}

fn show_filters(app: &App, collection: &Collection, all: &[usize], query: &Query) {
    let items = app.window.global::<Items>();
    let choices = |value: fn(&crate::library::item::Item) -> &String, current: &str| {
        let choices = filter_choices(collection, all, query, value);
        let at = choices
            .iter()
            .position(|(name, _)| name == current)
            .map_or(0, |at| at + 1);
        let names = choices
            .iter()
            .map(|(name, count)| format!("{name} ({})", number(*count)));
        (
            texts(["All".to_string()].into_iter().chain(names)),
            at as i32,
        )
    };
    let (countries, at) = choices(|item| &item.country, &query.country);
    items.set_countries(countries);
    items.set_country_at(at);
    let (periods, at) = choices(|item| &item.period, &query.period);
    items.set_periods(periods);
    items.set_period_at(at);
}

/// The values in the open menu entry, whatever the search says.
fn filter_choices(
    collection: &Collection,
    all: &[usize],
    query: &Query,
    value: fn(&crate::library::item::Item) -> &String,
) -> Vec<(String, usize)> {
    let of_kind = all.iter().filter(|&&position| {
        query.kind.is_empty()
            || browse::kind_of(collection, position, query.is_mixed()) == query.kind
    });
    browse::choices(of_kind.map(|&position| value(collection.item(position)).as_str()))
}

/// The value at a position in a filter, or "" for "All".
fn chosen(app: &App, at: i32, value: fn(&crate::library::item::Item) -> &String) -> String {
    let Some(collection) = app.collection() else {
        return String::new();
    };
    let query = app.query.borrow();
    let all = browse::items_of(&collection, &query.view, &installed_positions(app));
    let choices = filter_choices(&collection, &all, &query, value);
    let choice = choices.into_iter().nth((at - 1).max(0) as usize);
    if at == 0 {
        String::new()
    } else {
        choice.map(|(name, _)| name).unwrap_or_default()
    }
}

fn install_all_text(app: &App, collection: &Collection, found: &[Vec<usize>]) -> String {
    let installed = app.installed.borrow();
    let mut left: Vec<usize> = found.iter().flatten().copied().collect();
    left.retain(|&position| !installed.is_wanted(collection.item(position).id.id));
    if left.is_empty() || app.destination.borrow().is_none() {
        return String::new();
    }
    let plan = jobs::plan(collection, &installed, &left);
    format!(
        "{} all {} ({})",
        app.verb(),
        left.len(),
        format::size(plan.size)
    )
}

fn show_nothing(app: &App, title: &str, text: &str) {
    let items = app.window.global::<Items>();
    items.set_empty_title(title.into());
    items.set_empty_text(text.into());
    items.set_elsewhere(texts([]));
}

fn show_why_empty(app: &Rc<App>, query: &Query) {
    let items = app.window.global::<Items>();
    items.set_can_clear(query.has_filters());
    if app.scan.borrow().is_first() {
        show_nothing(
            app,
            "Reading your addons",
            "This can take a while for a large collection, but it only happens once.",
        );
    } else if query.has_filters() {
        let elsewhere = elsewhere(app);
        let text = match elsewhere.is_empty() {
            true => "Try fewer words, or clear the filters.".to_string(),
            false => format!("\"{}\" was found in other places.", query.text.trim()),
        };
        show_nothing(app, "Nothing matches here", &text);
        let name = |(section, count): &(Section, usize)| {
            format!("{} ({})", browse::section_name(*section), number(*count))
        };
        items.set_elsewhere(texts(elsewhere.iter().map(name)));
    } else if matches!(query.view, View::List(_)) {
        show_nothing(
            app,
            "This list is empty",
            "Select a train or route and tick this list under \"Lists\".",
        );
    } else if query.view == View::Installed {
        let title = format!("Nothing {} yet", app.past().to_lowercase());
        show_nothing(app, &title, "Pick something from Trains or Routes.");
    } else if app
        .collection()
        .is_some_and(|collection| collection.catalogue.items.is_empty())
    {
        // The folder is empty, or reading it was cancelled.
        show_nothing(
            app,
            "No addons here yet",
            "To read this folder, click its name at the top and then \"Look for new files\".",
        );
    } else {
        show_nothing(
            app,
            "Nothing here",
            "This collection has no items of this kind.",
        );
    }
}

/// Other sections where the search finds something.
fn elsewhere(app: &App) -> Vec<(Section, usize)> {
    let query = app.query.borrow();
    let Some(collection) = app.collection() else {
        return Vec::new();
    };
    let words = browse::words(&query.text);
    if words.is_empty() {
        return Vec::new();
    }
    // The open section counts as well if a filter hides part of it.
    let filters = [&query.kind, &query.country, &query.period];
    let hides_some = filters.iter().any(|filter| !filter.is_empty());
    let count = |section: Section| {
        let all = browse::items_of(&collection, &View::Section(section), &[]);
        let matching = all
            .iter()
            .filter(|&&position| browse::matches(&collection, position, &words));
        (section, matching.count())
    };
    Section::ALL
        .into_iter()
        .filter(|section| query.view != View::Section(*section) || hides_some)
        .map(count)
        .filter(|(_, count)| *count > 0)
        .collect()
}

// The rows on the screen

/// Slint asks only for the rows that are visible, so a large collection costs
/// no more than a small one.
pub struct Rows {
    app: Rc<App>,
    groups: Rc<Vec<Vec<usize>>>,
    columns: usize,
    notify: ModelNotify,
}

impl Model for Rows {
    type Data = Row;

    fn row_count(&self) -> usize {
        self.groups.len().div_ceil(self.columns)
    }

    fn row_data(&self, row: usize) -> Option<Row> {
        let first = row * self.columns;
        let last = (first + self.columns).min(self.groups.len());
        let groups = self.groups.get(first..last)?;
        let collection = self.app.collection()?;
        let cells = groups.iter().enumerate();
        let cells = cells.map(|(at, group)| cell(&self.app, &collection, first + at, group));
        Some(Row {
            cells: model(cells.collect()),
        })
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}

fn show_rows(app: &Rc<App>) {
    let items = app.window.global::<Items>();
    let rows = Rc::new(Rows {
        app: app.clone(),
        groups: app.found.borrow().clone(),
        columns: items.get_columns().max(1) as usize,
        notify: ModelNotify::default(),
    });
    *app.rows.borrow_mut() = Some(rows.clone());
    items.set_rows(ModelRc::from(rows));
    show_selected(app);
}

/// Shows the same rows again, for example with a new check mark.
pub fn update_rows(app: &Rc<App>) {
    let rows = app.rows.borrow().clone();
    if let Some(rows) = rows {
        for row in 0..rows.row_count() {
            rows.notify.row_changed(row);
        }
    }
}

pub fn picture_arrived(app: &Rc<App>) {
    update_rows(app);
}

pub fn show_selected(app: &App) {
    let selected = app.selected.get();
    let found = app.found.borrow();
    let at = selected.and_then(|item| found.iter().position(|group| group.contains(&item)));
    let at = at.map_or(-1, |at| at as i32);
    app.window.global::<Items>().set_selected(at);
}

fn cell(app: &App, collection: &Collection, index: usize, group: &[usize]) -> Cell {
    let first = group[0];
    let item = collection.item(first);
    let installed = app.installed.borrow();
    let is_wanted = |position: usize| installed.is_wanted(collection.item(position).id.id);
    let count = group
        .iter()
        .filter(|&&position| is_wanted(position))
        .count();
    let is_waiting = app.jobs.borrow().is_waiting(first);

    let name = match group.len() {
        1 => item.name.clone(),
        many => format!("{} ({many})", item.family),
    };
    let quick = match (group.len(), is_waiting, count) {
        (1, false, 0) if app.destination.borrow().is_some() => app.verb(),
        (1, false, 1) if app.query.borrow().view == View::Installed => "Remove",
        _ => "",
    };
    let past = app.past();
    let state = match (is_waiting, count, group.len()) {
        (true, ..) => "Waiting".to_string(),
        (_, 0, _) => String::new(),
        (_, _, 1) => past.to_string(),
        (_, some, _) => format!("{some} {}", past.to_lowercase()),
    };
    Cell {
        index: index as i32,
        id: first as i32,
        name: if name.is_empty() {
            "No name".into()
        } else {
            name.into()
        },
        line: if is_waiting {
            "Waiting".into()
        } else {
            second_line(collection, first).into()
        },
        kind: item.kind.as_str().into(),
        country: item.country.as_str().into(),
        period: item.period.as_str().into(),
        size: format::size(
            group
                .iter()
                .map(|&position| collection.item(position).size)
                .sum(),
        )
        .into(),
        state: state.into(),
        picture: app.pictures.get(item.key),
        installed: count > 0,
        quick: quick.into(),
    }
}

fn second_line(collection: &Collection, position: usize) -> String {
    let item = collection.item(position);
    let route = collection.route_name(position);
    if !route.is_empty() {
        return route.to_string();
    }
    // Scenery often has no country, and then the author says more.
    let origin = match (item.country.is_empty(), item.section) {
        (false, _) => &item.country,
        (true, Section::Trains) => &item.country,
        (true, _) => &item.author,
    };
    let known: Vec<&str> = [&item.period, origin]
        .into_iter()
        .map(String::as_str)
        .filter(|text| !text.is_empty())
        .collect();
    if known.is_empty() {
        item.kind.clone()
    } else {
        known.join(", ")
    }
}

/// Moves the selection with the keyboard and returns the row it is in now.
fn move_selection(app: &Rc<App>, cells: i32, rows: i32) -> i32 {
    let items = app.window.global::<Items>();
    let count = app.found.borrow().len() as i32;
    let columns = items.get_columns().max(1);
    if count == 0 {
        return 0;
    }
    let now = items.get_selected().max(0);
    let new = (now + cells + rows * columns).clamp(0, count - 1);
    let position = app.found.borrow()[new as usize][0];
    details::select(app, position);
    new / columns
}
