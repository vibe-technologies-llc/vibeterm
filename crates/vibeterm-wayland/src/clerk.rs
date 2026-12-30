use std::{
    collections::HashMap,
    os::fd::{AsFd, OwnedFd},
    process,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
        mpsc::Sender,
    },
};

use parking_lot::Mutex;
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, event_created_child,
    protocol::{
        wl_data_device::{self, WlDataDevice},
        wl_data_device_manager::{DndAction, WlDataDeviceManager},
        wl_data_offer::{self, WlDataOffer},
        wl_data_source::{self, WlDataSource},
        wl_seat::WlSeat,
        wl_surface::WlSurface,
    },
};
use wayland_protocols::wp::{
    primary_selection::zv1::client::{
        zwp_primary_selection_device_manager_v1::ZwpPrimarySelectionDeviceManagerV1,
        zwp_primary_selection_device_v1::{self, ZwpPrimarySelectionDeviceV1},
        zwp_primary_selection_offer_v1::{self, ZwpPrimarySelectionOfferV1},
        zwp_primary_selection_source_v1::{self, ZwpPrimarySelectionSourceV1},
    },
    text_input::zv3::client::{
        zwp_text_input_manager_v3::ZwpTextInputManagerV3,
        zwp_text_input_v3::{self, ContentHint, ContentPurpose, ZwpTextInputV3},
    },
};

use crate::{
    Arrived, Clipboard, Dragged, Error, Event, Result, Source, Waker,
    carrying::kind_of_a_tab,
    transfer::{self, FILES, TEXT},
};

const DND_ACTIONS_SINCE: u32 = 3;

#[derive(Clone, Debug, Default)]
struct OfferAction {
    action: Arc<AtomicU32>,
}

impl OfferAction {
    fn set(&self, action: WEnum<DndAction>) {
        let bits = match action {
            WEnum::Value(action) => action.bits(),
            WEnum::Unknown(_) => DndAction::None.bits(),
        };

        self.action.store(bits, Ordering::Release);
    }

    fn get(&self) -> Option<DndAction> {
        DndAction::from_bits(self.action.load(Ordering::Acquire))
    }
}

#[derive(Debug)]
struct Offered {
    kinds: Vec<String>,
}

#[derive(Debug)]
struct Drop {
    surface: WlSurface,
    offer: WlDataOffer,
    serial: u32,
    at: (f64, f64),
    is_a_tab: bool,
    is_accepted: bool,
    is_wanted: bool,
}

#[derive(Clone, Debug)]
enum AnyOffer {
    Data(WlDataOffer),
    Primary(ZwpPrimarySelectionOfferV1),
}

impl AnyOffer {
    fn receive(&self, kind: String, into: &OwnedFd) {
        match self {
            Self::Data(offer) => offer.receive(kind, into.as_fd()),
            Self::Primary(offer) => offer.receive(kind, into.as_fd()),
        }
    }

    fn destroy(&self) {
        match self {
            Self::Data(offer) => offer.destroy(),
            Self::Primary(offer) => offer.destroy(),
        }
    }
}

#[derive(Debug, Default)]
struct Composing {
    on: Option<WlSurface>,
    at: Option<(i32, i32, i32, i32)>,
    text: Option<String>,
    committed: Option<String>,
    shown: String,
}

#[derive(Debug)]
pub(crate) struct Addressee {
    pub surface: WlSurface,
    pub mail: Sender<Event>,
    pub arrived: Sender<Arrived>,
    pub waker: Waker,
}

#[derive(Debug, Default)]
pub(crate) struct Desk {
    data: Option<WlDataDevice>,
    primary: Option<ZwpPrimarySelectionDeviceV1>,
    input: Option<ZwpTextInputV3>,
    composing: Composing,
    windows: Vec<Addressee>,
    texts: HashMap<Clipboard, Arc<str>>,
    offers: HashMap<Clipboard, (AnyOffer, Offered)>,
    arriving: HashMap<u32, Offered>,
    drop: Option<Drop>,
}

#[derive(Debug)]
struct Office {
    queue: EventQueue<Desk>,
    desk: Desk,
}

#[derive(Clone, Debug)]
pub(crate) struct Clerk {
    office: Arc<Mutex<Office>>,
}

impl Clerk {
    pub fn at(connection: &Connection) -> Self {
        Self {
            office: Arc::new(Mutex::new(Office {
                queue: connection.new_event_queue(),
                desk: Desk::default(),
            })),
        }
    }

    pub fn serve(
        &self,
        window: Addressee,
        seat: &WlSeat,
        data: &WlDataDeviceManager,
        primary: Option<&ZwpPrimarySelectionDeviceManagerV1>,
        inputs: Option<&ZwpTextInputManagerV3>,
    ) {
        let mut office = self.office.lock();

        let handle = office.queue.handle();
        let desk = &mut office.desk;

        desk.windows.push(window);
        desk.data
            .get_or_insert_with(|| data.get_data_device(seat, &handle, ()));

        if desk.primary.is_none() {
            desk.primary = primary.map(|primary| primary.get_device(seat, &handle, ()));
        }

        if desk.input.is_none() {
            desk.input = inputs.map(|inputs| inputs.get_text_input(seat, &handle, ()));
        }
    }

    pub fn forget_the_window(&self, surface: &WlSurface) {
        let desk = &mut self.office.lock().desk;

        desk.windows.retain(|window| window.surface != *surface);

        if desk.composing.on.as_ref() == Some(surface) {
            desk.composing = Composing::default();
        }
    }

    pub fn compose_at(&self, on: &WlSurface, at: (i32, i32, i32, i32)) {
        let mut office = self.office.lock();

        let Desk {
            input, composing, ..
        } = &mut office.desk;

        if composing.on.as_ref() != Some(on) || composing.at == Some(at) {
            return;
        }

        if let Some(input) = input {
            let (x, y, width, height) = at;

            composing.at = Some(at);
            input.set_cursor_rectangle(x, y, width, height);
            input.commit();
        }
    }

    pub fn copy(&self, from: &WlDataDeviceManager, text: &str, serial: u32) {
        let mut office = self.office.lock();
        let text: Arc<str> = Arc::from(text);

        let source = from.create_data_source(&office.queue.handle(), Arc::clone(&text));

        for kind in kinds_of_a_copy() {
            source.offer(kind);
        }

        if let Some(data) = &office.desk.data {
            data.set_selection(Some(&source), serial);
        }

        office.desk.texts.insert(Clipboard::Clipboard, text);
    }

    pub fn copy_as_primary(
        &self,
        from: &ZwpPrimarySelectionDeviceManagerV1,
        text: &str,
        serial: u32,
    ) {
        let mut office = self.office.lock();
        let text: Arc<str> = Arc::from(text);

        let source = from.create_source(&office.queue.handle(), Arc::clone(&text));

        for kind in kinds_of_a_copy() {
            source.offer(kind);
        }

        if let Some(primary) = &office.desk.primary {
            primary.set_selection(Some(&source), serial);
        }

        office.desk.texts.insert(Clipboard::Primary, text);
    }

    pub fn paste(
        &self,
        clipboard: Clipboard,
        arrived: &Sender<Arrived>,
        waker: &Waker,
    ) -> Option<String> {
        let desk = &self.office.lock().desk;

        if let Some(text) = desk.texts.get(&clipboard) {
            return Some(text.to_string());
        }

        let (offer, offered) = desk.offers.get(&clipboard)?;
        let kind = transfer::preferred(&offered.kinds)?;
        let (from, into) = transfer::pipe()?;

        offer.receive(kind.to_owned(), &into);
        transfer::receive(
            from,
            kind == FILES,
            Source::Pasted(clipboard),
            arrived.clone(),
            waker.clone(),
            |_| {},
        );

        None
    }

    pub fn start_a_drag(&self, source: &WlDataSource, from: &WlSurface, serial: u32) {
        if let Some(data) = &self.office.lock().desk.data {
            data.start_drag(Some(source), from, None, serial);
        }
    }

    pub fn accept_the_drag(&self, on: &WlSurface, accepts: bool) {
        self.office.lock().desk.accept_the_drag(on, accepts);
    }

    pub fn has_work(&self) -> bool {
        self.office.lock().queue.prepare_read().is_none()
    }

    pub fn work(&self) -> Result<()> {
        let mut office = self.office.lock();

        let Office { queue, desk } = &mut *office;

        queue
            .dispatch_pending(desk)
            .map(|_| ())
            .map_err(|source| Error::NotUnderstood {
                source: Box::new(source),
            })
    }
}

impl Desk {
    fn accept_the_drag(&mut self, from: &WlSurface, accepts: bool) {
        let Some(drop) = self
            .drop
            .as_mut()
            .filter(|drop| drop.surface == *from && drop.is_a_tab && drop.is_accepted != accepts)
        else {
            return;
        };
        let actions = if accepts {
            DndAction::Move
        } else {
            DndAction::None
        };

        drop.is_accepted = accepts;
        drop.offer.accept(drop.serial, accepts.then(kind_of_a_tab));

        if drop.offer.version() >= DND_ACTIONS_SINCE {
            drop.offer.set_actions(actions, actions);
        }
    }

    fn offer(&mut self, clipboard: Clipboard, offer: Option<(AnyOffer, Offered)>) {
        let is_ours = offer
            .as_ref()
            .is_some_and(|(_, offered)| offered.kinds.contains(&kind_of_our_copy()));

        if !is_ours {
            self.texts.remove(&clipboard);
        }

        let before = match offer {
            Some(offer) => self.offers.insert(clipboard, offer),
            None => self.offers.remove(&clipboard),
        };

        if let Some((before, _)) = before {
            before.destroy();
        }
    }

    fn forget(&mut self, clipboard: Clipboard, text: &Arc<str>) {
        if self
            .texts
            .get(&clipboard)
            .is_some_and(|copied| Arc::ptr_eq(copied, text))
        {
            self.texts.remove(&clipboard);
        }
    }
}

impl Dispatch<WlDataDevice, ()> for Desk {
    event_created_child!(Desk, WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, OfferAction::default()),
    ]);

    fn event(
        desk: &mut Self,
        _: &WlDataDevice,
        event: wl_data_device::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_device::Event::DataOffer { id } => {
                desk.arriving
                    .insert(id.id().protocol_id(), Offered { kinds: Vec::new() });
            }

            wl_data_device::Event::Selection { id } => {
                let offer = id.and_then(|offer| {
                    let offered = desk.arriving.remove(&offer.id().protocol_id())?;

                    Some((AnyOffer::Data(offer), offered))
                });

                desk.offer(Clipboard::Clipboard, offer);
            }

            wl_data_device::Event::Enter {
                serial,
                surface,
                x,
                y,
                id: Some(offer),
            } => {
                let kinds = desk
                    .arriving
                    .get(&offer.id().protocol_id())
                    .map(|offered| offered.kinds.as_slice())
                    .unwrap_or_default();
                let is_a_tab = kinds.contains(&kind_of_a_tab());

                let is_wanted = !is_a_tab && transfer::preferred_for_a_drop(kinds).is_some();

                if !is_a_tab {
                    if is_wanted && offer.version() >= DND_ACTIONS_SINCE {
                        offer.set_actions(DndAction::Copy | DndAction::Move, DndAction::Copy);
                    }

                    offer.accept(
                        serial,
                        transfer::preferred_for_a_drop(kinds).map(str::to_owned),
                    );
                }

                let drop = Drop {
                    surface,
                    offer,
                    serial,
                    at: (x, y),
                    is_a_tab,
                    is_accepted: false,
                    is_wanted,
                };

                desk.tell_where_it_hangs(&drop);
                desk.drop = Some(drop);
            }

            wl_data_device::Event::Motion { x, y, .. } => {
                if let Some(mut drop) = desk.drop.take() {
                    drop.at = (x, y);
                    desk.tell_where_it_hangs(&drop);
                    desk.drop = Some(drop);
                }
            }

            wl_data_device::Event::Leave => {
                if let Some(Drop {
                    surface,
                    offer,
                    is_a_tab,
                    ..
                }) = desk.drop.take()
                {
                    desk.arriving.remove(&offer.id().protocol_id());
                    offer.destroy();

                    desk.tell(
                        &surface,
                        if is_a_tab {
                            Event::Dragged(Dragged::Left)
                        } else {
                            Event::Offered { at: None }
                        },
                    );
                }
            }

            wl_data_device::Event::Drop => desk.take_the_drop(),
            _ => {}
        }
    }
}

impl Dispatch<ZwpTextInputV3, ()> for Desk {
    fn event(
        desk: &mut Self,
        input: &ZwpTextInputV3,
        event: zwp_text_input_v3::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwp_text_input_v3::Event::Enter { surface } => {
                desk.composing = Composing {
                    on: Some(surface),
                    ..Composing::default()
                };
                input.enable();
                input.set_content_type(ContentHint::None, ContentPurpose::Terminal);
                input.commit();
            }

            zwp_text_input_v3::Event::Leave { .. } => {
                input.disable();
                input.commit();
                desk.compose(String::new());
                desk.composing = Composing::default();
            }

            zwp_text_input_v3::Event::PreeditString { text, .. } => {
                desk.composing.text = text;
            }

            zwp_text_input_v3::Event::CommitString { text } => {
                desk.composing.committed = text;
            }

            zwp_text_input_v3::Event::Done { .. } => {
                let text = desk.composing.text.take().unwrap_or_default();

                if let Some(text) = desk.composing.committed.take()
                    && let Some(on) = &desk.composing.on
                {
                    desk.tell(on, Event::Committed { text });
                }

                desk.compose(text);
            }

            _ => {}
        }
    }
}

impl Desk {
    fn compose(&mut self, text: String) {
        if text != self.composing.shown
            && let Some(on) = &self.composing.on
        {
            self.tell(on, Event::Composing { text: text.clone() });
            self.composing.shown = text;
        }
    }

    fn window_of(&self, surface: &WlSurface) -> Option<&Addressee> {
        self.windows
            .iter()
            .find(|window| window.surface == *surface)
    }

    fn tell(&self, surface: &WlSurface, event: Event) {
        if let Some(window) = self.window_of(surface)
            && window.mail.send(event).is_ok()
        {
            window.waker.wake();
        }
    }

    fn tell_where_it_hangs(&self, drop: &Drop) {
        let (x, y) = drop.at;

        if drop.is_a_tab {
            self.tell(&drop.surface, Event::Dragged(Dragged::Over { x, y }));
        } else if drop.is_wanted {
            self.tell(&drop.surface, Event::Offered { at: Some((x, y)) });
        }
    }

    fn take_the_drop(&mut self) {
        let Some(Drop {
            surface,
            offer,
            at: (x, y),
            is_a_tab,
            is_accepted,
            is_wanted,
            ..
        }) = self.drop.take()
        else {
            return;
        };

        let offered = self.arriving.remove(&offer.id().protocol_id());
        let action = offer.data::<OfferAction>().cloned().unwrap_or_default();

        if is_a_tab {
            if can_finish(is_accepted, offer.version(), action.get()) {
                offer.finish();
            }

            offer.destroy();
            self.tell(
                &surface,
                Event::Dragged(if is_accepted {
                    Dragged::Dropped
                } else {
                    Dragged::Left
                }),
            );
            return;
        }

        self.tell(&surface, Event::Offered { at: None });

        let kind = offered
            .as_ref()
            .and_then(|offered| transfer::preferred_for_a_drop(&offered.kinds));

        if is_wanted
            && let Some(kind) = kind
            && let Some(window) = self.window_of(&surface)
            && let Some((from, into)) = transfer::pipe()
        {
            offer.receive(kind.to_owned(), into.as_fd());
            transfer::receive(
                from,
                kind == FILES,
                Source::Dropped {
                    x: x as i32,
                    y: y as i32,
                },
                window.arrived.clone(),
                window.waker.clone(),
                move |is_whole| {
                    if can_finish(is_whole, offer.version(), action.get()) {
                        offer.finish();
                    }

                    offer.destroy();
                },
            );
        } else {
            offer.destroy();
        }
    }
}

impl Dispatch<WlDataOffer, OfferAction> for Desk {
    fn event(
        desk: &mut Self,
        offer: &WlDataOffer,
        event: wl_data_offer::Event,
        action: &OfferAction,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_offer::Event::Offer { mime_type } => {
                if let Some(offered) = desk.arriving.get_mut(&offer.id().protocol_id()) {
                    offered.kinds.push(mime_type);
                }
            }

            wl_data_offer::Event::Action { dnd_action } => {
                action.set(dnd_action);
            }

            _ => {}
        }
    }
}

impl Dispatch<ZwpPrimarySelectionDeviceV1, ()> for Desk {
    event_created_child!(Desk, ZwpPrimarySelectionDeviceV1, [
        zwp_primary_selection_device_v1::EVT_DATA_OFFER_OPCODE => (ZwpPrimarySelectionOfferV1, ()),
    ]);

    fn event(
        desk: &mut Self,
        _: &ZwpPrimarySelectionDeviceV1,
        event: zwp_primary_selection_device_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwp_primary_selection_device_v1::Event::DataOffer { offer } => {
                desk.arriving
                    .insert(offer.id().protocol_id(), Offered { kinds: Vec::new() });
            }

            zwp_primary_selection_device_v1::Event::Selection { id } => {
                let offer = id.and_then(|offer| {
                    let offered = desk.arriving.remove(&offer.id().protocol_id())?;

                    Some((AnyOffer::Primary(offer), offered))
                });

                desk.offer(Clipboard::Primary, offer);
            }

            _ => {}
        }
    }
}

impl Dispatch<ZwpPrimarySelectionOfferV1, ()> for Desk {
    fn event(
        desk: &mut Self,
        offer: &ZwpPrimarySelectionOfferV1,
        event: zwp_primary_selection_offer_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwp_primary_selection_offer_v1::Event::Offer { mime_type } = event
            && let Some(offered) = desk.arriving.get_mut(&offer.id().protocol_id())
        {
            offered.kinds.push(mime_type);
        }
    }
}

impl Dispatch<WlDataSource, Arc<str>> for Desk {
    fn event(
        desk: &mut Self,
        source: &WlDataSource,
        event: wl_data_source::Event,
        text: &Arc<str>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_source::Event::Send { mime_type, fd } if is_text(&mime_type) => {
                transfer::send(Arc::clone(text), fd);
            }

            wl_data_source::Event::Cancelled => {
                desk.forget(Clipboard::Clipboard, text);
                source.destroy();
            }

            _ => {}
        }
    }
}

impl Dispatch<ZwpPrimarySelectionSourceV1, Arc<str>> for Desk {
    fn event(
        desk: &mut Self,
        source: &ZwpPrimarySelectionSourceV1,
        event: zwp_primary_selection_source_v1::Event,
        text: &Arc<str>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwp_primary_selection_source_v1::Event::Send { mime_type, fd }
                if is_text(&mime_type) =>
            {
                transfer::send(Arc::clone(text), fd);
            }

            zwp_primary_selection_source_v1::Event::Cancelled => {
                desk.forget(Clipboard::Primary, text);
                source.destroy();
            }

            _ => {}
        }
    }
}

fn kind_of_our_copy() -> String {
    format!("application/x-vibeterm-copy-{}", process::id())
}

fn kinds_of_a_copy() -> impl Iterator<Item = String> {
    TEXT.map(str::to_owned)
        .into_iter()
        .chain([kind_of_our_copy()])
}

fn can_finish(is_accepted: bool, version: u32, action: Option<DndAction>) -> bool {
    is_accepted
        && version >= DND_ACTIONS_SINCE
        && matches!(action, Some(DndAction::Copy | DndAction::Move))
}

fn is_text(kind: &str) -> bool {
    TEXT.contains(&kind)
}

#[cfg(test)]
mod tests {
    use wayland_client::{WEnum, protocol::wl_data_device_manager::DndAction};

    use super::{OfferAction, can_finish};

    #[test]
    fn only_an_accepted_v3_drop_with_copy_or_move_sends_finish() {
        assert!(can_finish(true, 3, Some(DndAction::Copy)));
        assert!(can_finish(true, 3, Some(DndAction::Move)));
        assert!(!can_finish(true, 3, Some(DndAction::None)));
        assert!(!can_finish(true, 3, Some(DndAction::Ask)));
        assert!(!can_finish(
            true,
            3,
            Some(DndAction::Copy | DndAction::Move)
        ));
        assert!(!can_finish(true, 3, None));
        assert!(!can_finish(false, 3, Some(DndAction::Copy)));
        assert!(!can_finish(true, 2, Some(DndAction::Copy)));
    }

    #[test]
    fn an_offer_keeps_its_latest_action_across_clones() {
        let action = OfferAction::default();
        let reader = action.clone();

        assert_eq!(reader.get(), Some(DndAction::None));

        action.set(WEnum::Value(DndAction::Copy));

        assert_eq!(reader.get(), Some(DndAction::Copy));

        action.set(WEnum::Value(DndAction::Ask));

        assert_eq!(reader.get(), Some(DndAction::Ask));

        action.set(WEnum::Value(DndAction::Move));

        assert_eq!(reader.get(), Some(DndAction::Move));

        action.set(WEnum::Unknown(99));

        assert_eq!(reader.get(), Some(DndAction::None));
    }
}
