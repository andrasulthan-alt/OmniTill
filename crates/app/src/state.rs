//! Everything the screens look at. Each value is a signal: change it and what shows it follows.

use crate::ui::{Modal, Toast};
use leptos::prelude::*;
use omnitill_core::cart::Cart;
use omnitill_core::config::Connection;
use omnitill_core::model::*;
use omnitill_core::queue::Counts;
use omnitill_core::session::Session;
use std::cell::OnceCell;

#[derive(Clone, Debug, PartialEq)]
pub enum Screen {
    Loading,
    /// Asks for the database address. Carries an error to show.
    Setup(String),
    SignIn(String),
    Pending,
    Fatal(String),
    Till,
}

#[derive(Clone, Copy)]
pub struct App {
    pub screen: RwSignal<Screen>,
    pub route: RwSignal<String>,
    pub locked: RwSignal<bool>,
    /// Changes when a PIN is set or removed.
    pub pin_set: RwSignal<bool>,

    pub conn: RwSignal<Connection>,
    pub session: RwSignal<Option<Session>>,
    pub profile: RwSignal<Option<Profile>>,

    pub business: RwSignal<Business>,
    pub categories: RwSignal<Vec<Category>>,
    pub products: RwSignal<Vec<Product>>,
    pub rooms: RwSignal<Vec<Room>>,
    pub bookings: RwSignal<Vec<Booking>>,
    pub ingredients: RwSignal<Vec<Ingredient>>,
    pub shift: RwSignal<Option<Shift>>,

    pub online: RwSignal<bool>,
    pub waiting: RwSignal<Counts>,
    /// Milliseconds since 1970, 0 for never.
    pub last_sync: RwSignal<f64>,
    /// Goes up when sales changed here or on another device.
    pub sales_tick: RwSignal<u32>,
    pub stock_tick: RwSignal<u32>,

    pub cart: RwSignal<Cart>,
    pub cart_open: RwSignal<bool>,
    pub modals: RwSignal<Vec<Modal>>,
    pub toasts: RwSignal<Vec<Toast>>,
}

thread_local!(static APP: OnceCell<App> = const { OnceCell::new() });

pub fn app() -> App {
    APP.with(|a| {
        *a.get_or_init(|| App {
            screen: RwSignal::new(Screen::Loading),
            route: RwSignal::new(String::new()),
            locked: RwSignal::new(false),
            pin_set: RwSignal::new(false),
            conn: RwSignal::default(),
            session: RwSignal::new(None),
            profile: RwSignal::new(None),
            business: RwSignal::default(),
            categories: RwSignal::default(),
            products: RwSignal::default(),
            rooms: RwSignal::default(),
            bookings: RwSignal::default(),
            ingredients: RwSignal::default(),
            shift: RwSignal::new(None),
            online: RwSignal::new(true),
            waiting: RwSignal::default(),
            last_sync: RwSignal::new(0.0),
            sales_tick: RwSignal::new(0),
            stock_tick: RwSignal::new(0),
            cart: RwSignal::default(),
            cart_open: RwSignal::new(false),
            modals: RwSignal::default(),
            toasts: RwSignal::default(),
        })
    })
}

/// Sets a signal only when the value is new, so a routine refresh does not redraw the screen.
pub fn put<T: PartialEq + Send + Sync + 'static>(sig: RwSignal<T>, v: T) {
    if sig.with_untracked(|old| *old != v) {
        sig.set(v);
    }
}

impl App {
    pub fn role(&self) -> Role {
        self.profile.with(|p| p.as_ref().filter(|p| p.active).map_or(Role::Pending, |p| p.role))
    }
    pub fn is_manager(&self) -> bool {
        self.role().is_manager()
    }
    pub fn uid(&self) -> String {
        self.session.with_untracked(|s| s.as_ref().map(|s| s.user.id.clone()).unwrap_or_default())
    }
    pub fn email(&self) -> String {
        self.session.with(|s| s.as_ref().and_then(|s| s.user.email.clone()).unwrap_or_default())
    }
    pub fn name(&self) -> String {
        self.profile.with_untracked(|p| p.as_ref().map(|p| p.full_name.clone()).unwrap_or_default())
    }

    /// Forgets everything about the person who was signed in.
    pub fn reset(&self) {
        self.modals.set(vec![]);
        self.profile.set(None);
        self.session.set(None);
        self.shift.set(None);
        self.categories.set(vec![]);
        self.products.set(vec![]);
        self.rooms.set(vec![]);
        self.bookings.set(vec![]);
        self.ingredients.set(vec![]);
        self.cart.set(Cart::default());
        self.cart_open.set(false);
        self.waiting.set(Counts::default());
    }
}
