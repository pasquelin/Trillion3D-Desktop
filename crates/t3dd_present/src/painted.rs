//! The image the processor paints for a window, and the image of a view under it
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/359-editeur-affichage/001-editeur-affichage.md`).
//!
//! **What it is.** An interface drawn by the processor is a layer over the output of its window.
//! Its painter, on any one thread, hands what changed (`PaintedLayer::hand`): a few rectangles,
//! never the whole image again. A pass of the graph of the window sends them through the upload
//! ring and copies each into the output, which the window keeps from one image to the next. No
//! image of the interface is kept apart on the card: the output is that image.
//!
//! **The view.** A texture of the graph shows through a rectangle of the interface
//! (`ViewPlace`), copied on the card into the output: no pixel of it passes by the processor. The
//! two passes write disjoint pixels: what the interface paints under the view is never sent.
//!
//! **Over the view.** The rectangles of the interface over it (a bar of tools and its shadow, a
//! gizmo) are its covers, their colours multiplied by their opacity. A pass sends what changed of
//! them to a texture of the graph kept from one image to the next (`declare_covers`); who draws the
//! view blends them there, in the pass that draws it, and the copy of the view then carries both. A
//! view that moves under a still bar sends nothing.
//!
//! **What an image sends.** Every rectangle changed since the last image known in the output, the
//! age of a buffer (Khronos, `EGL_EXT_buffer_age`): an image replaced before it was drawn, or lost,
//! costs nothing but its rectangles sent again. An output made again holds nothing: its first image
//! is whole.
//!
//! **Threads.** Two packets turn between the painter and the image: the one the image reads, the one
//! handed. The head of each image takes the newest once, before anything of the image reads it, so
//! that its passes agree. Atomic words and exchanges of a reference: nobody waits, and nothing is
//! allocated once the packets hold the largest image sent. At rest nothing is handed, so no image
//! is asked.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use arc_swap::ArcSwapOption;
use t3dd_base::mix::mix_into;
use t3dd_base::{HasErrorCode, NameKey, PERMILLE_U32};
use t3dd_gpu::{
    BufferRange, BufferTexels, GpuDevice, GpuError, TextureCopy, TextureFormat, TextureId,
    TextureRegion,
};
use t3dd_render_graph::{
    ContributionId, CurrentTexture, CurrentTextures, DeclaredResource, DeclaredTexture,
    DeclaredTextureDesc, Extent, ImageFacts, ImportedTexture, PassContext, PassRecord, PassSet,
    PassSetBuilder, ReadStage, RecordFault, RenderGraphError, Stamp, Use, UseToken,
};

use crate::counters::OutputCounters;
use crate::final_pass::DRAWN_OUTPUT;
use crate::settings::{MOST_IN_FLIGHT, PresentPaintedSettings};
use crate::stage::OutputShared;

/// Fixed (format): the name of the pass that sends the painted image, as `render_graph.pass.list`
/// says it.
pub(crate) const PAINTED_PASS: NameKey = match NameKey::new("present_painted") {
    Ok(key) => key,
    Err(_) => panic!("`present_painted` is a name key"),
};
/// Fixed (format): the name of the pass that copies the view into its place.
pub(crate) const VIEW_PASS: NameKey = match NameKey::new("present_view") {
    Ok(key) => key,
    Err(_) => panic!("`present_view` is a name key"),
};

/// Fixed (format): the name of the pass that sends what the interface shows over the view.
pub(crate) const COVERS_PASS: NameKey = match NameKey::new("present_covers") {
    Ok(key) => key,
    Err(_) => panic!("`present_covers` is a name key"),
};
/// Fixed (format): the texture of the graph that holds what the interface shows over the view.
const COVERS_HELD: NameKey = match NameKey::new("present_covers_held") {
    Ok(key) => key,
    Err(_) => panic!("`present_covers_held` is a name key"),
};

/// Fixed (structure): the room for rectangles of a set of changes, the highest value of
/// `present.painted.changed_rects_most`.
const AREAS_ROOM: usize = *PresentPaintedSettings::CHANGED_RECTS_MOST_RANGE.end() as usize;

/// Fixed (structure): the rectangles of the interface over a view, at most: each is one copy more
/// and cuts those of the view.
const COVERS_MOST: usize = 16;

/// Fixed (structure): the packets of a painter: the one the image reads, the one handed.
const PACKETS: usize = 2;

/// Fixed (structure): the images whose changes are remembered until one is known in the output:
/// those in flight, twice. Past them, an image is sent whole.
const REMEMBERED: usize = 2 * MOST_IN_FLIGHT as usize;

/// Fixed (format): the stamp of a pass that sends what is painted once it is all there: it records
/// nothing, and is then skipped.
const HELD_STAMP: Stamp = Stamp(0);

/// Fixed (math): the rows whose bytes, less those of one, give the step from a row to the next.
const TWO_ROWS: u32 = 2;

/// Fixed (format): the number of no image: the painted images are numbered from one.
const NO_IMAGE: u64 = 0;

/// Fixed (format): the number of no form of a graph: they are numbered from one.
const NO_FORM: u64 = 0;

/// Fixed (format): the word of no texture.
const NO_TEXTURE: u64 = 0;

/// Fixed (format): the least step of a slice of the upload ring that starts rows of texels: the
/// bytes of a texel of the standard range.
const TEXEL_STEP: u32 = 4;

/// A rectangle of a window, in its pixels, from its top left corner.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Area {
    /// The column of its left edge.
    pub x: u32,
    /// The row of its top edge.
    pub y: u32,
    /// Its width.
    pub w: u32,
    /// Its height.
    pub h: u32,
}

impl Area {
    /// The rectangle of corner `x`, `y` and of size `w` by `h`.
    pub const fn new(x: u32, y: u32, w: u32, h: u32) -> Self {
        Self { x, y, w, h }
    }

    /// The whole of an image of `extent`.
    pub const fn of([w, h]: [u32; crate::PAIR]) -> Self {
        Self { x: 0, y: 0, w, h }
    }

    /// Whether it holds no pixel.
    pub const fn is_empty(&self) -> bool {
        self.w == 0 || self.h == 0
    }

    /// Its right edge, outside it.
    pub const fn right(&self) -> u32 {
        self.x.saturating_add(self.w)
    }

    /// Its bottom edge, outside it.
    pub const fn bottom(&self) -> u32 {
        self.y.saturating_add(self.h)
    }

    /// Its pixels, counted.
    const fn pixels(&self) -> u64 {
        self.w as u64 * self.h as u64
    }

    /// The part of it in `other`; `None` when they share no pixel.
    pub fn cut_to(&self, other: Self) -> Option<Self> {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let cut = Self {
            x,
            y,
            w: self.right().min(other.right()).saturating_sub(x),
            h: self.bottom().min(other.bottom()).saturating_sub(y),
        };
        (!cut.is_empty()).then_some(cut)
    }

    /// Whether it lies within `outer`.
    pub const fn within(&self, outer: &Self) -> bool {
        self.x >= outer.x
            && self.y >= outer.y
            && self.right() <= outer.right()
            && self.bottom() <= outer.bottom()
    }

    /// The least rectangle that holds it and `other`.
    fn bounding(&self, other: &Self) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Self {
            x,
            y,
            w: self.right().max(other.right()) - x,
            h: self.bottom().max(other.bottom()) - y,
        }
    }
}

/// Gives `each` the parts of `area` in none of `holes`: rectangles that share no pixel. No
/// allocation: as deep as the holes, a few at most.
pub(crate) fn outside(area: Area, holes: &[Area], each: &mut dyn FnMut(Area)) {
    if area.is_empty() {
        return;
    }
    let Some((hole, rest)) = holes.split_first() else {
        each(area);
        return;
    };
    let Some(shared) = area.cut_to(*hole) else {
        outside(area, rest, each);
        return;
    };
    for part in [
        // Above and under the hole, at the whole width; then at its left and at its right.
        Area::new(area.x, area.y, area.w, shared.y - area.y),
        Area::new(
            area.x,
            shared.bottom(),
            area.w,
            area.bottom() - shared.bottom(),
        ),
        Area::new(area.x, shared.y, shared.x - area.x, shared.h),
        Area::new(
            shared.right(),
            shared.y,
            area.right() - shared.right(),
            shared.h,
        ),
    ] {
        outside(part, rest, each);
    }
}

/// What changed in a painted image since the one before: the whole image, or a few rectangles, none
/// sharing a pixel with another.
///
/// A rectangle held by one kept adds nothing; those that share a pixel are joined; past the bound,
/// the pair whose union adds the fewest pixels is joined, so that two changes far apart stay two
/// rectangles.
#[derive(Clone, Debug)]
pub struct ChangedAreas {
    kept: [Area; AREAS_ROOM],
    count: usize,
    whole: bool,
    /// The rectangles kept at most.
    most: usize,
}

impl Default for ChangedAreas {
    fn default() -> Self {
        Self::none()
    }
}

impl ChangedAreas {
    /// Nothing changed.
    pub const fn none() -> Self {
        Self {
            kept: [Area::new(0, 0, 0, 0); AREAS_ROOM],
            count: 0,
            whole: false,
            most: AREAS_ROOM,
        }
    }

    /// The whole image changed.
    pub const fn whole() -> Self {
        let mut changed = Self::none();
        changed.whole = true;
        changed
    }

    /// The rectangle `area` changed too. No allocation: a few passes over those held; full, the
    /// pairs weighed once.
    pub fn add(&mut self, area: Area) {
        if !self.whole && !area.is_empty() {
            self.keep(area);
        }
    }

    /// The whole image changed, from now on.
    pub fn set_whole(&mut self) {
        self.whole = true;
        self.count = 0;
    }

    /// Nothing changed, in place.
    pub fn clear(&mut self) {
        self.whole = false;
        self.count = 0;
    }

    /// Whether nothing changed.
    pub const fn is_empty(&self) -> bool {
        !self.whole && self.count == 0
    }

    /// Whether the whole image changed.
    pub const fn is_whole(&self) -> bool {
        self.whole
    }

    /// The rectangles that changed; none when the whole image did.
    pub fn areas(&self) -> &[Area] {
        self.kept.get(..self.count).unwrap_or(&[])
    }

    /// Nothing changed, in place, `most` rectangles kept at most from now on.
    fn restart(&mut self, most: usize) {
        self.clear();
        self.most = most.clamp(1, AREAS_ROOM);
    }

    /// Adds `other`, cut to an image of `extent`; the whole image instead, when the rectangles hold
    /// as many pixels as it (its rows then go in one copy).
    fn join(&mut self, other: &Self, extent: [u32; crate::PAIR]) {
        if self.whole {
            return;
        }
        if other.whole {
            self.set_whole();
            return;
        }
        let image = Area::of(extent);
        for area in other.areas() {
            if let Some(area) = area.cut_to(image) {
                self.keep(area);
            }
        }
        let pixels: u64 = self.areas().iter().map(Area::pixels).sum();
        if pixels >= image.pixels() {
            self.set_whole();
        }
    }

    /// The rectangle at `at` of those kept, or `pending` past them.
    fn item(&self, at: usize, pending: Area) -> Area {
        self.areas().get(at).copied().unwrap_or(pending)
    }

    /// Lets the rectangle at `at` go, the last one in its place.
    fn let_go(&mut self, at: usize) {
        let last = self.count - 1;
        self.kept.swap(at, last);
        self.count = last;
    }

    /// Keeps `area`, as the type says.
    fn keep(&mut self, area: Area) {
        let mut pending = area;
        // One pending rectangle at a time: a join puts the joined one back here, its room free.
        loop {
            if self.areas().iter().any(|held| pending.within(held)) {
                return;
            }
            let mut at = 0;
            while at < self.count {
                let held = self.item(at, pending);
                if pending.cut_to(held).is_some() {
                    pending = pending.bounding(&held);
                    self.let_go(at);
                    // The rectangle grew: those passed may share a pixel with it now.
                    at = 0;
                } else {
                    at += 1;
                }
            }
            if self.count < self.most {
                if let Some(place) = self.kept.get_mut(self.count) {
                    *place = pending;
                    self.count += 1;
                }
                return;
            }
            // Full: the pair, among those kept and the pending one, whose union adds the fewest
            // pixels.
            let mut best = (0, self.count, u64::MAX);
            for one in 0..self.count {
                for other in one + 1..=self.count {
                    let (a, b) = (self.item(one, pending), self.item(other, pending));
                    let added = a
                        .bounding(&b)
                        .pixels()
                        .saturating_sub(a.pixels().saturating_add(b.pixels()));
                    if added < best.2 {
                        best = (one, other, added);
                    }
                }
            }
            let (one, other, _) = best;
            let joined = self.item(one, pending).bounding(&self.item(other, pending));
            if other < self.count {
                // Two kept: the pending one takes the room of one of them.
                if let Some(place) = self.kept.get_mut(other) {
                    *place = pending;
                }
            }
            self.let_go(one);
            pending = joined;
        }
    }
}

/// Where a view shows through the painted image: its rectangle, and the rectangles of the interface
/// over it, blended with it by the opacity of each pixel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ViewPlace {
    area: Area,
    covers: [Area; COVERS_MOST],
    count: usize,
}

impl ViewPlace {
    /// A view in `area`, nothing over it.
    pub const fn new(area: Area) -> Self {
        Self {
            area,
            covers: [Area::new(0, 0, 0, 0); COVERS_MOST],
            count: 0,
        }
    }

    /// Its rectangle: the view is drawn at this size, from the corner of its texture.
    pub const fn area(&self) -> Area {
        self.area
    }

    /// The rectangles of the interface over it.
    pub fn covers(&self) -> &[Area] {
        self.covers.get(..self.count).unwrap_or(&[])
    }

    /// The interface shows in `area` over the view: `false`, nothing noted, past sixteen
    /// rectangles. The part of `area` out of the view changes nothing.
    pub fn cover(&mut self, area: Area) -> bool {
        let Some(area) = area.cut_to(self.area) else {
            return true;
        };
        let Some(place) = self.covers.get_mut(self.count) else {
            return false;
        };
        *place = area;
        self.count += 1;
        true
    }

    /// It in an image of `extent`; `None` when nothing of it is there.
    fn cut_to(&self, extent: [u32; crate::PAIR]) -> Option<Self> {
        let mut cut = Self::new(self.area.cut_to(Area::of(extent))?);
        for cover in self.covers() {
            // As many as it held: always room.
            let _ = cut.cover(*cover);
        }
        Some(cut)
    }

    /// Gives `each` the rectangles the interface shows over the view, none sharing a pixel with
    /// another: a pixel is blended once.
    pub fn over(&self, each: &mut dyn FnMut(Area)) {
        self.over_in(self.area, each);
    }

    /// Gives `each` the parts of `area` the interface shows over the view.
    fn over_in(&self, area: Area, each: &mut dyn FnMut(Area)) {
        for (at, cover) in self.covers().iter().enumerate() {
            if let Some(part) = area.cut_to(*cover) {
                // Those before it gave the pixels they share.
                outside(part, self.covers().get(..at).unwrap_or(&[]), each);
            }
        }
    }
}

/// What each painted image changed, until one is known in the output.
#[derive(Debug)]
struct Ledger {
    /// The changes of each image, by its number modulo `REMEMBERED`.
    changes: [ChangedAreas; REMEMBERED],
    /// The number of the next image.
    next: u64,
    /// The first number the output may not hold.
    unknown_from: u64,
    /// Whether the output holds nothing: the next image is whole.
    fresh: bool,
}

impl Ledger {
    /// Nothing painted yet, the images numbered from `next`.
    fn new(next: u64) -> Self {
        Self {
            changes: [const { ChangedAreas::none() }; REMEMBERED],
            next,
            unknown_from: next,
            fresh: true,
        }
    }

    /// The place of the image `number`.
    fn place(number: u64) -> usize {
        usize::try_from(number % REMEMBERED as u64).unwrap_or(0)
    }

    /// An image of `extent` painted, `changed` since the one before, `most` rectangles sent at most:
    /// its number, and what it sends in `sent`. No allocation: a join per image remembered.
    fn hand(
        &mut self,
        changed: &ChangedAreas,
        extent: [u32; crate::PAIR],
        most: usize,
        sent: &mut ChangedAreas,
    ) -> u64 {
        let number = self.next;
        self.next += 1;
        if let Some(own) = self.changes.get_mut(Self::place(number)) {
            own.restart(most);
            if core::mem::take(&mut self.fresh) {
                own.set_whole();
            } else {
                own.join(changed, extent);
            }
        }
        sent.restart(most);
        if number - self.unknown_from >= REMEMBERED as u64 {
            sent.set_whole();
            return number;
        }
        for before in self.unknown_from..=number {
            if let Some(changes) = self.changes.get(Self::place(before)) {
                sent.join(changes, extent);
            }
        }
        number
    }

    /// The output holds the image `number`, or a later one.
    fn applied(&mut self, number: u64) {
        self.unknown_from = self
            .unknown_from
            .max(number.saturating_add(1))
            .min(self.next);
    }

    /// The output was made again: it holds nothing, and an image painted before tells nothing of it.
    fn forget(&mut self) {
        self.unknown_from = self.next;
        self.fresh = true;
    }
}

/// A rectangle of a packet: where it goes, and its rows in the bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Piece {
    area: Area,
    /// The first byte of its first row.
    offset: usize,
    /// The bytes from a row to the next.
    row_bytes: u32,
    /// Its bytes, the last row without its padding.
    bytes: usize,
}

/// Rectangles of a packet sent together, and their bytes, side by side in those of the packet.
#[derive(Debug, Default)]
struct Section {
    /// Its rectangles, which share no pixel; the offset of each is from the start of the section.
    pieces: Vec<Piece>,
    /// Its first byte among those of the packet.
    start: usize,
    /// Its bytes.
    held: usize,
}

impl Section {
    /// Empty, its bytes from `start`. Its room is kept from one image to the next.
    fn begin(&mut self, start: usize) {
        self.pieces.clear();
        self.start = start;
        self.held = 0;
    }

    /// Adds `area`, in texels of `texel` bytes.
    fn push(&mut self, area: Area, texel: u32, steps: Steps) {
        let packed = area.w.saturating_mul(texel);
        let row_bytes = packed.next_multiple_of(steps.row);
        let offset = self.held.next_multiple_of(length(steps.slice));
        let bytes = length(row_bytes) * length(area.h - 1) + length(packed);
        self.pieces.push(Piece {
            area,
            offset,
            row_bytes,
            bytes,
        });
        self.held = offset + bytes;
    }

    /// The byte after its last one.
    const fn end(&self) -> usize {
        self.start + self.held
    }

    /// Its bytes in those of its packet, `bytes`.
    fn texels<'p>(&self, bytes: &'p [u8]) -> &'p [u8] {
        bytes.get(self.start..self.end()).unwrap_or(&[])
    }

    /// Has `paint` write each of its rectangles in `bytes`, those of its packet.
    fn paint(&self, bytes: &mut [u8], paint: &mut dyn FnMut(Area, usize, &mut [u8])) {
        for piece in &self.pieces {
            let first = self.start + piece.offset;
            if let Some(rows) = bytes.get_mut(first..first + piece.bytes) {
                paint(piece.area, length(piece.row_bytes), rows);
            }
        }
    }

    /// Sends it by the upload ring and copies its rectangles into `to`, which holds `extent`
    /// texels: whether it is recorded. `false` when the ring has no room: too small, it grows at the
    /// next points of service, which the graph asks, and the next images send it again. No fault: the
    /// form would be given up for it.
    fn send(
        &self,
        ctx: &mut PassContext<'_>,
        shared: &OutputShared,
        bytes: &[u8],
        (to, extent): (TextureId, [u32; crate::PAIR]),
    ) -> Result<bool, RecordFault> {
        if self.pieces.is_empty() {
            return Ok(true);
        }
        let texels = self.texels(bytes);
        let mut written = Ok(());
        let sent = ctx.recorder().upload(texels.len(), &mut |into| {
            written = into.write(0, texels);
        });
        let range = match sent {
            Ok(range) => range,
            Err(GpuError::UploadFull { .. }) => {
                shared.painted.refused.store(true, Ordering::Release);
                OutputCounters::count(&shared.counters.painted_refused);
                return Ok(false);
            }
            Err(error) => return Err(RecordFault { code: error.code() }),
        };
        written.map_err(|error| RecordFault { code: error.code() })?;
        for piece in &self.pieces {
            let Some(area) = piece.area.cut_to(Area::of(extent)) else {
                continue;
            };
            ctx.recorder().copy_texture(&TextureCopy::BufferToTexture {
                from: BufferTexels {
                    range: BufferRange {
                        buffer: range.buffer,
                        offset: range.offset + t3dd_base::saturated_u64(piece.offset),
                        bytes: t3dd_base::saturated_u64(piece.bytes),
                    },
                    row_bytes: piece.row_bytes,
                },
                to: at_corner(to, area.x, area.y),
                extent: [area.w, area.h],
            });
        }
        shared
            .counters
            .painted_bytes
            .fetch_add(t3dd_base::saturated_u64(self.held), Ordering::Relaxed);
        Ok(true)
    }
}

/// What a painted image sends to one output.
#[derive(Debug)]
struct Packet {
    /// Its number.
    number: u64,
    /// The output it was painted for.
    output: TextureId,
    /// The view under it.
    view: Option<ViewPlace>,
    /// The number of the image that placed that view there.
    placed: u64,
    /// What it changes around the view.
    around: Section,
    /// What it changes over the view, for a texture that holds the covers of the image before; empty
    /// when every cover changed, sent from [`Self::covers`] then.
    changed: Section,
    /// The covers whole, for a texture that holds nothing: that of a form just made, without the
    /// painter asked anything.
    covers: Section,
    /// Whether it changes nothing the interface shows over its view.
    keeps_covers: bool,
    /// Its texels, those of its sections; past them, the room of a larger one.
    bytes: Vec<u8>,
}

impl Packet {
    /// An empty packet, painted for `output`.
    fn new(output: TextureId) -> Self {
        Self {
            number: NO_IMAGE,
            output,
            view: None,
            placed: NO_IMAGE,
            around: Section::default(),
            changed: Section::default(),
            covers: Section::default(),
            keeps_covers: false,
            bytes: Vec::new(),
        }
    }

    /// Lays out `sent`, of an image of `extent` in texels of `texel` bytes, without what the view
    /// hides. Its room is kept from one image to the next.
    fn lay_out(
        &mut self,
        sent: &ChangedAreas,
        extent: [u32; crate::PAIR],
        texel: u32,
        steps: Steps,
    ) {
        let whole = [Area::of(extent)];
        let renewed = sent.is_whole();
        let areas = if renewed { &whole[..] } else { sent.areas() };
        let holes = self
            .view
            .as_ref()
            .map_or(&[][..], |view| core::slice::from_ref(&view.area));
        self.around.begin(0);
        for area in areas {
            outside(*area, holes, &mut |part| {
                self.around.push(part, texel, steps);
            });
        }
        self.changed.begin(self.around.end());
        if let Some(view) = &self.view
            && !renewed
        {
            for area in areas {
                view.over_in(*area, &mut |part| self.changed.push(part, texel, steps));
            }
        }
        self.keeps_covers = self.view.is_some() && !renewed && self.changed.pieces.is_empty();
        self.covers.begin(self.changed.end());
        if let Some(view) = &self.view {
            view.over(&mut |part| self.covers.push(part, texel, steps));
        }
        let held = self.covers.end();
        if self.bytes.len() < held {
            self.bytes.resize(held, 0);
        }
    }

    /// Has `paint` write its rectangles.
    fn paint(&mut self, paint: &mut dyn FnMut(Area, usize, &mut [u8])) {
        for section in [&self.around, &self.changed, &self.covers] {
            section.paint(&mut self.bytes, paint);
        }
    }
}

/// A count of 32 bits as a length: every target of the engine has at least as many.
fn length(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

/// The steps the device asks of texels in its upload ring.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Steps {
    /// Of a row.
    row: u32,
    /// Of the first row of a rectangle.
    slice: u32,
}

/// Wakes the painter: called on a thread of the image or of presentation, it never waits.
type Waker = Box<dyn Fn() + Send + Sync>;

/// What an output keeps for its painted image: read and written by its painter, its passes, its
/// stage and its thread of presentation, without a lock.
pub(crate) struct PaintedWords {
    /// Whether a painter holds the output.
    opened: AtomicBool,
    /// The number after the last painted image, kept from one painter to the next.
    next: AtomicU64,
    /// The packet handed, not taken by an image yet.
    newest: ArcSwapOption<Packet>,
    /// The packet the image reads: changed only by the head of an image.
    taken: ArcSwapOption<Packet>,
    /// The number of the packet the image being made recorded; `NO_IMAGE` without one.
    written: AtomicU64,
    /// Whether the upload ring could not take it: no room.
    refused: AtomicBool,
    /// Whether it could not take the covers of a view: the view of that image is drawn under what
    /// the texture held before.
    covers_refused: AtomicBool,
    /// The images in a row that could not take them.
    covers_missed: AtomicU32,
    /// The form of the graph whose texture the image being made filled with the covers of its
    /// packet; `NO_FORM` when it did not.
    covers_written: AtomicU64,
    /// The form whose texture holds the covers of the last number known in the output, or of a later
    /// one; `NO_FORM` when none does.
    covers_held: AtomicU64,
    /// The last number known in the output.
    applied: AtomicU64,
    /// The output that holds it, by its word.
    holds: AtomicU64,
    /// The output whose painted image was presented once, by its word.
    presented: AtomicU64,
    /// The stage of the last image begun then, whose images are numbered from the start again.
    begun_stage: AtomicU64,
    /// The number of that image in its stage.
    begun_image: AtomicU64,
    /// The output whose painted image was presented again by an image begun after, by its word: the
    /// first is on the screen.
    shown: AtomicU64,
    /// The images the card did not run whole: what the copy of the view is made again for.
    lost: AtomicU64,
    /// The images asked again in a row for the packet of the image: not in the output.
    retried: AtomicU32,
    /// Whether the painter asks to be woken once its packet is taken.
    wanted: AtomicBool,
    waker: ArcSwapOption<Waker>,
    /// The steps of the device (`Steps`), 0 before one is read.
    row_step: AtomicU32,
    slice_step: AtomicU32,
    /// `present.painted.changed_rects_most`.
    rects_most: AtomicU32,
    /// `present.painted.retries_most`.
    retries_most: AtomicU32,
}

impl core::fmt::Debug for PaintedWords {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PaintedWords")
            .field("opened", &self.opened)
            .field("next", &self.next)
            .field("applied", &self.applied)
            .finish_non_exhaustive()
    }
}

impl PaintedWords {
    /// The words under the declared defaults, no painter.
    pub(crate) fn new() -> Self {
        let words = Self {
            opened: AtomicBool::new(false),
            next: AtomicU64::new(NO_IMAGE + 1),
            newest: ArcSwapOption::empty(),
            taken: ArcSwapOption::empty(),
            written: AtomicU64::new(NO_IMAGE),
            refused: AtomicBool::new(false),
            covers_refused: AtomicBool::new(false),
            covers_missed: AtomicU32::new(0),
            covers_written: AtomicU64::new(NO_FORM),
            covers_held: AtomicU64::new(NO_FORM),
            applied: AtomicU64::new(NO_IMAGE),
            holds: AtomicU64::new(NO_TEXTURE),
            presented: AtomicU64::new(NO_TEXTURE),
            begun_stage: AtomicU64::new(0),
            begun_image: AtomicU64::new(0),
            shown: AtomicU64::new(NO_TEXTURE),
            lost: AtomicU64::new(0),
            retried: AtomicU32::new(0),
            wanted: AtomicBool::new(false),
            waker: ArcSwapOption::empty(),
            row_step: AtomicU32::new(0),
            slice_step: AtomicU32::new(0),
            rects_most: AtomicU32::new(0),
            retries_most: AtomicU32::new(0),
        };
        words.apply(&PresentPaintedSettings::default());
        words
    }

    /// Applies the settings: each read at its next use.
    pub(crate) fn apply(&self, settings: &PresentPaintedSettings) {
        self.rects_most
            .store(settings.changed_rects_most, Ordering::Relaxed);
        self.retries_most
            .store(settings.retries_most, Ordering::Relaxed);
    }

    /// Reads the steps `device` asks of texels in its upload ring. Off the image.
    pub(crate) fn follow_device(&self, device: &GpuDevice) {
        // One texel in two rows, less one: the step of a row, as `upload_texels` lays it.
        let bytes = |rows| device.texels_upload_bytes([1, rows], TextureFormat::Bgra8Unorm);
        let (Some(one), Some(two)) = (bytes(1), bytes(TWO_ROWS)) else {
            return;
        };
        let slice = device.capabilities().profile().limits.upload_align_bytes;
        self.set_steps(Steps {
            row: t3dd_base::saturated_u32_of(two - one),
            slice: slice.max(1).next_multiple_of(TEXEL_STEP),
        });
    }

    /// Writes the steps of the device.
    fn set_steps(&self, steps: Steps) {
        self.slice_step.store(steps.slice, Ordering::Relaxed);
        // Last: read first, it says both.
        self.row_step.store(steps.row, Ordering::Release);
    }

    /// The steps of the device; `None` before one is read.
    fn steps(&self) -> Option<Steps> {
        let row = self.row_step.load(Ordering::Acquire);
        (row != 0).then(|| Steps {
            row,
            slice: self.slice_step.load(Ordering::Relaxed).max(1),
        })
    }

    /// Takes the newest packet for the image that begins, and wakes a painter that waits for it. By
    /// the head of the image, before its plan: every pass of the image then reads the same one.
    pub(crate) fn latch(&self) {
        if !self.opened.load(Ordering::Acquire) {
            return;
        }
        if let Some(packet) = self.newest.swap(None) {
            self.taken.store(Some(packet));
            // The bound is of one painted image.
            self.retried.store(0, Ordering::Relaxed);
        }
        if self.wanted.load(Ordering::Acquire) && self.wanted.swap(false, Ordering::AcqRel) {
            self.wake();
        }
    }

    /// Puts a view at `area` in the image being made, without a painter.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub(crate) fn place_view(&self, area: Area) {
        let mut packet = Packet::new(TextureId::from_raw(t3dd_base::RawHandle::new(
            0,
            core::num::NonZeroU32::MIN,
        )));
        packet.view = Some(ViewPlace::new(area));
        packet.placed = self.next.fetch_add(1, Ordering::Relaxed);
        self.taken.store(Some(Arc::new(packet)));
    }

    /// Wakes the painter, when there is one.
    pub(crate) fn wake(&self) {
        if let Some(waker) = self.waker.load().as_ref() {
            waker();
        }
    }

    /// Whether the packet of the image is not known in the output yet.
    fn pending(&self) -> bool {
        self.taken
            .load()
            .as_ref()
            .is_some_and(|packet| packet.number > self.applied.load(Ordering::Acquire))
    }

    /// Whether a painted image waits for an image of the window.
    pub(crate) fn awaits(&self) -> bool {
        self.newest.load().is_some() || self.pending()
    }

    /// Whether the packet of the image was painted for the output `current`.
    fn fits(&self, current: Option<CurrentTexture>) -> bool {
        self.taken
            .load()
            .as_ref()
            .is_some_and(|packet| current.is_some_and(|current| current.texture == packet.output))
    }

    /// Whether the output `texture` may be shown: it holds a painted image, or the image being made
    /// wrote one. An output just made whose first image found no room is not shown, nor an image
    /// whose covers found none: the screen keeps the one before until they are sent, for a bounded
    /// number of images (`present.painted.retries_most`): a card without memory freezes no window.
    /// Always for a window nobody paints.
    pub(crate) fn shows(&self, texture: TextureId) -> bool {
        !self.opened.load(Ordering::Acquire)
            || (!self.covers_refused.load(Ordering::Acquire) || self.covers_missed_enough())
                && (self.written.load(Ordering::Acquire) != NO_IMAGE
                    || self.holds.load(Ordering::Acquire) == texture.raw().to_word())
    }

    /// Whether images enough lacked the covers of their view in a row, or none is asked after this one.
    fn covers_missed_enough(&self) -> bool {
        let most = self.retries_most.load(Ordering::Relaxed);
        self.covers_missed.load(Ordering::Relaxed) >= most
            || self.retried.load(Ordering::Relaxed) >= most
    }

    /// The output `texture` was presented for the image `image`, the last one begun being `begun`,
    /// each by its stage then its number:
    /// whether another image is asked, once per output. A presentation is only asked of the system:
    /// that of an image begun after it, at a later refresh, says the first is on the screen, and
    /// wakes the painter ([`PaintedLayer::shown`]); two images presented in one turn say nothing. By
    /// the thread of presentation; two atomic reads the other times.
    pub(crate) fn presented(
        &self,
        texture: TextureId,
        image: (u64, u64),
        begun: (u64, u64),
    ) -> bool {
        let word = texture.raw().to_word();
        if !self.opened.load(Ordering::Acquire) || self.shown.load(Ordering::Relaxed) == word {
            return false;
        }
        if self.presented.load(Ordering::Acquire) != word {
            self.begun_stage.store(begun.0, Ordering::Relaxed);
            self.begun_image.store(begun.1, Ordering::Relaxed);
            self.presented.store(word, Ordering::Release);
            return true;
        }
        let begun_then = (
            self.begun_stage.load(Ordering::Relaxed),
            self.begun_image.load(Ordering::Relaxed),
        );
        if image > begun_then {
            self.shown.store(word, Ordering::Release);
            self.wake();
        }
        false
    }

    /// Notes how the image that returned ended, `whole` when the card ran it all, the window having
    /// the output `output` now: whether another is asked, its packet not in the output. Asked a
    /// bounded number of times in a row (`present.painted.retries_most`). An image in the output
    /// whose presentation is lost is asked again by the thread of presentation, as any image.
    pub(crate) fn settle(
        &self,
        whole: bool,
        output: Option<(TextureId, [u32; crate::PAIR])>,
    ) -> bool {
        if !self.opened.load(Ordering::Acquire) {
            return false;
        }
        let written = self.written.swap(NO_IMAGE, Ordering::AcqRel);
        let refused = self.refused.swap(false, Ordering::AcqRel);
        let covers = self.covers_written.swap(NO_FORM, Ordering::AcqRel);
        // Two images in flight share the word: one that says nothing never starts the count again.
        if self.covers_refused.swap(false, Ordering::AcqRel) {
            // A few images: it never comes round.
            self.covers_missed.fetch_add(1, Ordering::Relaxed);
        } else if covers != NO_FORM {
            self.covers_missed.store(0, Ordering::Relaxed);
        }
        let taken = self.taken.load();
        if whole {
            if covers != NO_FORM {
                self.covers_held.store(covers, Ordering::Release);
            }
            if written != NO_IMAGE
                && let Some(packet) = taken.as_ref()
            {
                self.holds
                    .store(packet.output.raw().to_word(), Ordering::Release);
                // Around the view and over it, or neither: the next packet leaves from one image.
                if !refused {
                    self.applied.store(written, Ordering::Release);
                }
                if covers == NO_FORM && !packet.keeps_covers {
                    // An image without a view, or refused: the texture is left behind.
                    self.covers_held.store(NO_FORM, Ordering::Release);
                }
            }
        } else {
            self.lost.fetch_add(1, Ordering::Relaxed);
            self.covers_held.store(NO_FORM, Ordering::Release);
        }
        if whole && !refused {
            self.retried.store(0, Ordering::Relaxed);
            return false;
        }
        // An output made again meanwhile waits for the whole image its painter was woken for.
        let stays = taken
            .as_ref()
            .is_some_and(|packet| output.is_some_and(|(texture, _)| texture == packet.output));
        stays
            && self.retried.fetch_add(1, Ordering::Relaxed)
                < self.retries_most.load(Ordering::Relaxed)
    }
}

/// The output a painter paints for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PaintTarget {
    /// Its size, in pixels: the painted image has it.
    pub extent: [u32; crate::PAIR],
    /// Its format, already encoded for the screen: `Bgra8Unorm`, or `Rgba8Unorm` where a surface
    /// carries no other.
    pub format: TextureFormat,
    /// Whether it holds no painted image yet: every pixel is asked of the next one.
    pub fresh: bool,
}

/// What became of an image handed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Handed {
    /// Taken: the next refresh of the display shows it, and it replaces one handed before and not
    /// drawn yet.
    Taken,
    /// Nothing changed: no image is asked.
    Nothing,
    /// The window has no output now: the painter is woken once it has one.
    NoOutput,
    /// The output has another size: nothing was painted, paint at this one.
    OtherSize([u32; crate::PAIR]),
    /// The image takes a packet at this very moment: the changes are kept, hand again once woken.
    Busy,
}

/// The side of the painter of a window: one per output, on one thread at a time. Dropped, the output
/// is no longer painted.
pub struct PaintedLayer {
    shared: Arc<OutputShared>,
    packets: Vec<Arc<Packet>>,
    ledger: Ledger,
    /// The output painted last.
    output: Option<TextureId>,
    /// The view placed last, and the number of the image that placed it.
    view: Option<ViewPlace>,
    placed: u64,
    /// Whether changes noted in the ledger were not handed.
    owed: bool,
    /// The changes of the image being handed, and what it sends: kept here, not on the stack.
    changed: ChangedAreas,
    sent: ChangedAreas,
}

impl core::fmt::Debug for PaintedLayer {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PaintedLayer")
            .field("window", &self.shared.window())
            .field("next", &self.ledger.next)
            .finish_non_exhaustive()
    }
}

impl PaintedLayer {
    /// The painter of the output `shared`; `None` while another holds it. `waker` is called when
    /// the painter has something to do: the output made again, or the packet it waits for taken
    /// ([`Self::ready`]). It is called on a thread of the image: it wakes a loop, and never waits.
    ///
    /// The output is painted once its graph carries [`declare_painted`].
    pub fn open(shared: &Arc<OutputShared>, waker: Box<dyn Fn() + Send + Sync>) -> Option<Self> {
        let words = &shared.painted;
        if words.opened.swap(true, Ordering::AcqRel) {
            return None;
        }
        words.presented.store(NO_TEXTURE, Ordering::Release);
        words.shown.store(NO_TEXTURE, Ordering::Release);
        words.waker.store(Some(Arc::new(waker)));
        Some(Self {
            shared: Arc::clone(shared),
            packets: Vec::with_capacity(PACKETS),
            ledger: Ledger::new(words.next.load(Ordering::Acquire)),
            output: None,
            view: None,
            placed: NO_IMAGE,
            owed: false,
            changed: ChangedAreas::none(),
            sent: ChangedAreas::none(),
        })
    }

    /// The output to paint for; `None` while the window has none.
    pub fn target(&self) -> Option<PaintTarget> {
        self.shared.output_cell().read().map(|output| PaintTarget {
            extent: output.extent,
            format: output.format,
            fresh: self.output != Some(output.texture),
        })
    }

    /// Whether the window shows an image of this painter, in the output it has now, presented twice
    /// so that the first is on the screen: what lets another display of the window end without a
    /// gap. The painter is woken once it does.
    pub fn shown(&self) -> bool {
        self.output.is_some_and(|output| {
            self.shared.painted.shown.load(Ordering::Acquire) == output.raw().to_word()
        }) && self.target().is_some_and(|target| !target.fresh)
    }

    /// Whether an image took the last one handed: another painted now is not painted for nothing.
    /// When not, the painter is woken once it is: at most one image a refresh, whatever changes.
    pub fn ready(&self) -> bool {
        let words = &self.shared.painted;
        if words.newest.load().is_none() {
            return true;
        }
        words.wanted.store(true, Ordering::Release);
        // Taken between the two looks, nobody would wake it.
        words.newest.load().is_none()
    }

    /// The last image handed, by its number, and the output it was painted for; none before the first.
    /// Whether the card ran it: [`OutputShared::holds_painted`].
    pub fn last_handed(&self) -> Option<(u64, PaintTarget, TextureId)> {
        let output = self.output?;
        let target = self.target().filter(|target| !target.fresh)?;
        Some((self.ledger.next.checked_sub(1)?, target, output))
    }

    /// Says what came before the image handed next: its painter rested, or painted all along. Without
    /// it, a refresh without news is taken for a rest.
    pub fn say_lead(&self, lead: crate::Lead) {
        self.shared.say_lead(lead);
    }

    /// Hands an image of `extent`, `changed` since the one before, over `view`. `paint` writes each
    /// rectangle sent: given the rectangle, the bytes from a row to the next and its rows, in the
    /// format of the output. It is called at once, for a few rectangles, in no order; never for a
    /// pixel the view hides. Over the view, a colour is multiplied by its opacity, and a pixel where
    /// nothing is painted is zero; the covers are written whole each time, beside what changed of
    /// them: they stay in the packet, and leave it for a texture made again.
    ///
    /// A view is placed once its texture is in its cell: before, the interface paints its place. The
    /// place it leaves, and the covers it receives, are sent without being said changed.
    ///
    /// Cost: the bytes of the rectangles, copied into the packet: a part changed over the view twice,
    /// alone and with its cover. No wait; no allocation once the packets held as large an image.
    pub fn hand(
        &mut self,
        extent: [u32; crate::PAIR],
        changed: &ChangedAreas,
        view: Option<&ViewPlace>,
        paint: &mut dyn FnMut(Area, usize, &mut [u8]),
    ) -> Handed {
        let words = &self.shared.painted;
        let (Some(output), Some(steps)) = (self.shared.output_cell().read(), words.steps()) else {
            return Handed::NoOutput;
        };
        if output.extent != extent {
            return Handed::OtherSize(output.extent);
        }
        if self.output != Some(output.texture) {
            self.output = Some(output.texture);
            self.ledger.forget();
        }
        let applied = words.applied.load(Ordering::Acquire);
        if applied != NO_IMAGE {
            self.ledger.applied(applied);
        }
        let view = view.and_then(|view| view.cut_to(extent));
        let moved = self.view != view;
        if changed.is_empty() && !moved && !self.owed && !self.ledger.fresh {
            return Handed::Nothing;
        }
        self.changed.clear();
        self.changed.join(changed, extent);
        if moved {
            let left = self.view.as_ref();
            if let Some(left) = left
                && view.is_none_or(|view| view.area != left.area)
            {
                self.changed.add(left.area);
            }
            // One kept where it was is in the texture of the covers: a line that changes its width
            // sends no bar again.
            let known = left.map_or(&[][..], ViewPlace::covers);
            for cover in view.iter().flat_map(ViewPlace::covers) {
                if !known.contains(cover) {
                    self.changed.add(*cover);
                }
            }
            self.view = view;
            self.placed = self.ledger.next;
        }
        let most = length(words.rects_most.load(Ordering::Relaxed));
        let number = self
            .ledger
            .hand(&self.changed, extent, most, &mut self.sent);
        // The one before, not taken by an image: its rectangles leave with this one.
        drop(words.newest.swap(None));
        if self.packets.len() < PACKETS {
            self.packets.push(Arc::new(Packet::new(output.texture)));
        }
        let free = self
            .packets
            .iter_mut()
            .position(|packet| Arc::get_mut(packet).is_some())
            .and_then(|at| self.packets.get_mut(at));
        let Some(shared_packet) = free else {
            self.owed = true;
            words.wanted.store(true, Ordering::Release);
            self.shared.ask_image();
            return Handed::Busy;
        };
        if let Some(packet) = Arc::get_mut(shared_packet) {
            packet.number = number;
            packet.output = output.texture;
            packet.view = self.view;
            packet.placed = self.placed;
            let texel = t3dd_base::saturated_u32_of(output.format.texel_bytes());
            packet.lay_out(&self.sent, extent, texel, steps);
            packet.paint(paint);
        }
        words.newest.store(Some(Arc::clone(shared_packet)));
        self.owed = false;
        words.next.store(self.ledger.next, Ordering::Release);
        self.shared.ask_image();
        Handed::Taken
    }
}

impl Drop for PaintedLayer {
    fn drop(&mut self) {
        let words = &self.shared.painted;
        words.next.store(self.ledger.next, Ordering::Release);
        words.waker.store(None);
        words.newest.store(None);
        words.taken.store(None);
        // Last: another painter opens on words without a packet.
        words.opened.store(false, Ordering::Release);
    }
}

impl OutputShared {
    /// Whether a painter holds the output: who draws a view under its interface declares the passes of
    /// both ([`declare_painted`]), and takes the place of [`PAINTED_CONTRIBUTION`].
    pub fn is_painted(&self) -> bool {
        self.painted.opened.load(Ordering::Acquire)
    }

    /// Whether the output `texture` holds the painted image `number`, or a later one, run whole by the
    /// card ([`PaintedLayer::last_handed`]).
    pub fn holds_painted(&self, texture: TextureId, number: u64) -> bool {
        let applied = self.painted.applied.load(Ordering::Acquire);
        applied != NO_IMAGE
            && applied >= number
            && self.painted.holds.load(Ordering::Acquire) == texture.raw().to_word()
    }

    /// Where the view shows in the image being made, as its painter placed it; `None` without a
    /// view. Read by the passes that draw the view, at each image: the same answer until the next
    /// one begins. The view is drawn at this size, from the corner of its texture.
    pub fn view_area(&self) -> Option<Area> {
        self.view_place().map(|view| view.area)
    }

    /// The same with the rectangles of the interface over it, which the pass that draws the view
    /// blends from the texture of [`declare_covers`].
    pub fn view_place(&self) -> Option<ViewPlace> {
        let taken = self.painted.taken.load();
        taken.as_ref().and_then(|packet| packet.view)
    }

    /// The number of the painted image that gave [`Self::view_place`] what it answers: for the stamp
    /// of a pass that reads it.
    pub fn view_placed(&self) -> u64 {
        let taken = self.painted.taken.load();
        taken.as_ref().map_or(NO_IMAGE, |packet| packet.placed)
    }
}

/// One of the textures a pass copies.
#[derive(Clone, Copy)]
struct Side {
    import: DeclaredTexture,
    token: UseToken,
}

/// Fixed (format): the contribution of a painted interface without a view ([`painted_alone`]). Who
/// declares a view under the interface withdraws it as it deposits its own, and deposits it again
/// when the view leaves: one writer of the output at a time, and never none.
pub const PAINTED_CONTRIBUTION: ContributionId = ContributionId(u32::from_be_bytes(*b"pntd"));

/// Fixed (structure): the rank of the painted interface among the contributions of an output: last.
const PAINTED_RANK: u16 = 1;

/// The contribution of the painted interface of the output `shared`, without a view under it.
///
/// # Errors
///
/// What the graph refuses of its passes.
pub fn painted_alone(shared: &Arc<OutputShared>) -> Result<PassSet, RenderGraphError> {
    let mut set = PassSetBuilder::new(PAINTED_CONTRIBUTION, PAINTED_RANK);
    declare_painted(&mut set, shared, None);
    set.finish()
}

/// Declares in `set`, the contribution of the caller to the output `shared`, the passes that fill
/// it: `present_view`, which copies the texture `view` of that contribution into the place its
/// painter gives it, then `present_painted`, which sends the painted image around it.
///
/// Declared last: the passes that draw `view` come before in the same contribution. `view` has the
/// format of the output (`OutputShared::output_format`), encoded for the screen, and holds at least
/// [`OutputShared::view_area`], drawn from its corner, what the interface shows over it blended in
/// ([`declare_covers`]). A current import, kept by its owner, lets the interface change without the
/// view drawn again. No other pass may import [`DRAWN_OUTPUT`]: one writer fills the image. A module
/// that lays something over the view (the panel of measures) takes the output by
/// `PassSetBuilder::overlay_texture`, in a contribution of a higher rank, and stays within
/// [`OutputShared::view_area`]: the view is copied again when its place changes, and in the graph
/// made again as that module goes away, so that nothing of it is left. What lies out of the view is
/// sent once: it may not be written over.
pub fn declare_painted(
    set: &mut PassSetBuilder,
    shared: &Arc<OutputShared>,
    view: Option<DeclaredTexture>,
) {
    let output = set.import_texture(
        DRAWN_OUTPUT,
        ImportedTexture::Current(shared.output_cell().clone()),
        Use::CopySource,
        Use::CopySource,
    );
    if let Some(view) = view {
        let mut pass = set.pass(VIEW_PASS);
        let from = Side {
            import: view,
            token: pass.copy_from(DeclaredResource::Texture(view)).token(),
        };
        let to = Side {
            import: output,
            token: pass.copy_to(DeclaredResource::Texture(output)).token(),
        };
        pass.optional().keeps_output();
        pass.record(Box::new(ViewCopy {
            shared: Arc::clone(shared),
            from,
            to,
        }));
    }
    // The last writer of the output: due whenever the view is, it says the output holds its image.
    let mut pass = set.pass(PAINTED_PASS);
    let to = Side {
        import: output,
        token: pass.copy_to(DeclaredResource::Texture(output)).token(),
    };
    pass.optional().keeps_output();
    pass.record(Box::new(PaintedSend {
        shared: Arc::clone(shared),
        to,
    }));
}

/// Declares in `set`, the contribution that draws the view of the output `shared`, the pass
/// `present_covers`, which sends what the interface shows over that view, and gives the texture it
/// keeps: of the format `format` of the output, a pixel of it for a pixel of the window, its colours
/// multiplied by their opacity. Only the rectangles of [`ViewPlace::over`] hold something.
///
/// Declared before the pass that draws the view as the screen takes it, which reads the texture in
/// its fragments and lays each rectangle over the view: `source + (1 - opacity) * view`.
///
/// # Errors
///
/// What the graph refuses of the texture.
pub fn declare_covers(
    set: &mut PassSetBuilder,
    shared: &Arc<OutputShared>,
    format: TextureFormat,
) -> Result<DeclaredTexture, RenderGraphError> {
    let held = set.texture(
        COVERS_HELD,
        &DeclaredTextureDesc {
            extent: Extent::OutputScaled {
                permille: PERMILLE_U32,
            },
            format,
            mips: 1,
            layers: 1,
            samples: 1,
        },
    );
    set.export_texture(held, Use::Sampled(ReadStage::Fragment))?;
    let mut pass = set.pass(COVERS_PASS);
    let to = pass.copy_to(DeclaredResource::Texture(held)).token();
    pass.optional().keeps_output();
    pass.record(Box::new(CoversSend {
        shared: Arc::clone(shared),
        to,
    }));
    Ok(held)
}

/// The code of the pass `present_covers`.
struct CoversSend {
    shared: Arc<OutputShared>,
    to: UseToken,
}

impl CoversSend {
    /// Whether the texture of the image of `facts`, made with the form of the graph, holds the covers
    /// known in the output.
    fn held(&self, facts: &ImageFacts) -> bool {
        self.shared.painted.covers_held.load(Ordering::Acquire) == facts.form()
    }

    /// Whether the image of `facts` has something to send.
    fn sends(&self, facts: &ImageFacts) -> bool {
        let words = &self.shared.painted;
        let taken = words.taken.load();
        taken.as_ref().is_some_and(|packet| {
            packet.view.is_some()
                && (!self.held(facts) || (words.pending() && !packet.keeps_covers))
        })
    }
}

impl PassRecord for CoversSend {
    /// New at each image that sends: its tape names the upload ring. The same at the others: the
    /// graph reads it whether the pass is due or not, and would have the view drawn again.
    fn stamp(&self, image: &ImageFacts) -> Stamp {
        if self.sends(image) {
            Stamp::ALWAYS
        } else {
            HELD_STAMP
        }
    }

    /// Due when it has something to send: else its texture keeps its content.
    fn due(&self, image: &ImageFacts, _current: &CurrentTextures<'_>) -> bool {
        self.sends(image)
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let texture = ctx.texture(self.to).ok_or(NO_SIDE)?;
        let facts = *ctx.facts();
        let words = &self.shared.painted;
        let taken = words.taken.load();
        let Some(packet) = taken.as_ref() else {
            return Ok(());
        };
        let section = if self.held(&facts) && !packet.changed.pieces.is_empty() {
            &packet.changed
        } else {
            &packet.covers
        };
        let into = (texture, facts.capacity());
        if section.send(ctx, &self.shared, &packet.bytes, into)? {
            words.covers_written.store(facts.form(), Ordering::Release);
        } else {
            words.covers_refused.store(true, Ordering::Release);
        }
        Ok(())
    }
}

/// The fault of a pass whose texture is not there: never recorded without it, not due then.
const NO_SIDE: RecordFault = RecordFault {
    code: t3dd_render_graph::codes::UNKNOWN_RESOURCE,
};

/// The code of the pass `present_painted`.
struct PaintedSend {
    shared: Arc<OutputShared>,
    to: Side,
}

impl PassRecord for PaintedSend {
    /// New at each image while its packet is not in the output: a tape that names the upload ring is
    /// never kept. Then one that records nothing.
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        if self.shared.painted.pending() {
            Stamp::ALWAYS
        } else {
            HELD_STAMP
        }
    }

    fn due(&self, _image: &ImageFacts, current: &CurrentTextures<'_>) -> bool {
        self.shared.painted.fits(current.get(self.to.import))
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let output = ctx.current(self.to.token).ok_or(NO_SIDE)?;
        let words = &self.shared.painted;
        let taken = words.taken.load();
        let Some(packet) = taken.as_ref().filter(|_| words.pending()) else {
            return Ok(());
        };
        let into = (output.texture, output.extent);
        if packet.around.send(ctx, &self.shared, &packet.bytes, into)? {
            OutputCounters::count(&self.shared.counters.painted_sent);
            words.written.store(packet.number, Ordering::Release);
        }
        Ok(())
    }
}

/// The first level of `texture`, from the texel `x`, `y`.
pub(crate) fn at_corner(texture: TextureId, x: u32, y: u32) -> TextureRegion {
    TextureRegion {
        x,
        y,
        ..TextureRegion::corner(texture)
    }
}

/// The code of the pass `present_view`.
struct ViewCopy {
    shared: Arc<OutputShared>,
    from: Side,
    to: Side,
}

impl PassRecord for ViewCopy {
    /// Its place, and the images lost: the graph follows the content of its textures.
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        let lost = self.shared.painted.lost.load(Ordering::Relaxed);
        Stamp(mix_into(self.shared.view_placed(), lost))
    }

    /// Due when a view is placed in this output, its texture of the format of a copy.
    fn due(&self, _image: &ImageFacts, current: &CurrentTextures<'_>) -> bool {
        let output = current.get(self.to.import);
        if self.shared.view_area().is_none() || !self.shared.painted.fits(output) {
            return false;
        }
        // A texture of the graph itself is no current one: its declaration gives its format.
        let same = current
            .get(self.from.import)
            .is_none_or(|view| output.is_some_and(|output| output.format == view.format));
        if !same {
            OutputCounters::count(&self.shared.counters.format_mismatch);
        }
        same
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let output = ctx.current(self.to.token).ok_or(NO_SIDE)?;
        let texture = ctx.texture(self.from.token).ok_or(NO_SIDE)?;
        let held = ctx.current(self.from.token).map(|view| view.extent);
        let Some(place) = self.shared.view_area() else {
            return Ok(());
        };
        // A view drawn smaller than its place, while it follows it, fills its corner. One of the graph
        // is never drawn past the image: a window made much larger keeps the textures of its former
        // size until its graph is made again.
        let [w, h] = held.unwrap_or(ctx.facts().extent());
        ctx.recorder().copy_texture(&TextureCopy::TextureToTexture {
            from: TextureRegion::corner(texture),
            to: at_corner(output.texture, place.x, place.y),
            extent: [place.w.min(w), place.h.min(h)],
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixed (test): the size of the images painted.
    const IMAGE: [u32; crate::PAIR] = [100, 80];
    /// Fixed (test): the rectangles an image sends at most.
    const MOST: usize = PresentPaintedSettings::CHANGED_RECTS_MOST_DEFAULT as usize;
    /// Fixed (test): the steps of a device that asks the largest ones.
    const STEPS: Steps = Steps {
        row: 256,
        slice: 256,
    };

    fn changes(areas: &[Area]) -> ChangedAreas {
        let mut changed = ChangedAreas::none();
        for area in areas {
            changed.add(*area);
        }
        changed
    }

    /// `changed`, cut to `IMAGE`, `MOST` rectangles at most.
    fn cut(changed: &ChangedAreas) -> ChangedAreas {
        let mut kept = ChangedAreas::none();
        kept.restart(MOST);
        kept.join(changed, IMAGE);
        kept
    }

    fn hand(ledger: &mut Ledger, changed: &ChangedAreas) -> (u64, ChangedAreas) {
        let mut sent = ChangedAreas::none();
        let number = ledger.hand(changed, IMAGE, MOST, &mut sent);
        (number, sent)
    }

    /// How many of `areas` hold each pixel of `IMAGE`.
    fn holders(areas: &[Area]) -> Vec<u32> {
        let mut counts = Vec::new();
        for y in 0..IMAGE[1] {
            for x in 0..IMAGE[0] {
                let pixel = Area::new(x, y, 1, 1);
                let held = areas.iter().filter(|area| pixel.within(area)).count();
                counts.push(u32::try_from(held).unwrap_or(u32::MAX));
            }
        }
        counts
    }

    /// An output of `IMAGE`, its texture of rank `rank`, as its thread of presentation makes it.
    fn output(shared: &OutputShared, rank: u32) {
        let texture = TextureId::from_raw(t3dd_base::test_support::handle_at(rank));
        shared.set_output(Some((texture, IMAGE, TextureFormat::Bgra8Unorm)));
    }

    /// An output of `IMAGE` on a device of the steps `STEPS`, and its painter.
    fn painter() -> (Arc<OutputShared>, PaintedLayer) {
        let shared = Arc::new(OutputShared::new(t3dd_platform::WindowId::from_raw(
            t3dd_base::test_support::handle_at(0),
        )));
        shared.painted.set_steps(STEPS);
        output(&shared, 1);
        let layer = PaintedLayer::open(&shared, Box::new(|| {}))
            .unwrap_or_else(|| panic!("the painter of the output"));
        (shared, layer)
    }

    /// An image of the window that draws the packet handed, and ends `whole`.
    fn image(shared: &OutputShared, whole: bool) -> bool {
        let words = &shared.painted;
        words.latch();
        if words.pending()
            && let Some(packet) = words.taken.load().as_ref()
        {
            words.written.store(packet.number, Ordering::Release);
        }
        words.settle(whole, shared.output())
    }

    /// The areas a hand of `changed` paints.
    fn painted(
        layer: &mut PaintedLayer,
        changed: &ChangedAreas,
        view: Option<&ViewPlace>,
    ) -> Vec<Area> {
        let mut areas = Vec::new();
        let handed = layer.hand(IMAGE, changed, view, &mut |area, _, _| areas.push(area));
        assert_eq!(handed, Handed::Taken);
        areas
    }

    /// The parts of a rectangle out of holes that share pixels cover the rest, each pixel once.
    /// Fault seen failing: the corners given by two parts.
    #[test]
    fn the_parts_out_of_holes_cover_the_rest_once() {
        let area = Area::new(5, 5, 60, 50);
        let holes = [
            Area::new(10, 10, 20, 20),
            Area::new(25, 20, 30, 10),
            Area::new(0, 0, 8, 8),
            Area::new(60, 50, 40, 30),
        ];
        let mut parts = Vec::new();
        outside(area, &holes, &mut |part| parts.push(part));
        let (inside, held, hole) = (holders(&[area]), holders(&parts), holders(&holes));
        for ((inside, held), hole) in inside.iter().zip(&held).zip(&hole) {
            assert_eq!(*held, u32::from(*inside == 1 && *hole == 0));
        }
    }

    /// Past the bound, a rectangle far away stays as it is; no two share a pixel. Fault seen failing:
    /// the last one joined to the first kept, across the image.
    #[test]
    fn past_the_bound_the_nearest_pair_is_joined() {
        let far = Area::new(90, 70, 10, 10);
        let mut given: Vec<Area> = (0..u32::try_from(MOST).unwrap_or(0))
            .map(|at| Area::new(3 * (at % 4), 3 * (at / 4), 2, 2))
            .collect();
        given.push(far);
        let kept = cut(&changes(&given));
        assert_eq!(kept.areas().len(), MOST);
        assert!(kept.areas().contains(&far), "{:?}", kept.areas());
        assert!(kept.areas().iter().all(|area| area.w < 50 && area.h < 50));
        assert!(holders(kept.areas()).iter().all(|holders| *holders <= 1));
    }

    /// Rectangles that share pixels are joined before they are counted; the whole image is sent only
    /// when they cover it. Fault seen failing: the shared pixels counted twice.
    #[test]
    fn the_whole_image_is_sent_only_when_the_changes_cover_it() {
        let two = cut(&changes(&[
            Area::new(0, 0, 60, 80),
            Area::new(30, 0, 60, 80),
        ]));
        assert_eq!(two.areas(), [Area::new(0, 0, 90, 80)]);
        let all = cut(&changes(&[
            Area::new(0, 0, 60, 80),
            Area::new(30, 0, 70, 80),
        ]));
        assert!(all.is_whole());
    }

    /// The changes of the images not known in the output leave again with the next one. Fault seen
    /// failing: the changes of an image replaced lost.
    #[test]
    fn the_changes_not_known_applied_are_sent_again() {
        let mut ledger = Ledger::new(1);
        let (first, whole) = hand(&mut ledger, &ChangedAreas::none());
        assert!(whole.is_whole(), "an output holds nothing at first");
        ledger.applied(first);
        let (a, b) = (Area::new(0, 0, 10, 10), Area::new(90, 70, 20, 20));
        assert_eq!(hand(&mut ledger, &changes(&[a])).1.areas(), [a]);
        let (second, both) = hand(&mut ledger, &changes(&[b]));
        assert_eq!(both.areas(), [a, Area::new(90, 70, 10, 10)], "cut");
        ledger.applied(second);
        ledger.applied(first);
        assert!(hand(&mut ledger, &ChangedAreas::none()).1.is_empty());
        // None known applied over more images than remembered.
        for _ in 1..REMEMBERED {
            assert!(!hand(&mut ledger, &changes(&[a])).1.is_whole());
        }
        assert!(hand(&mut ledger, &changes(&[a])).1.is_whole());
    }

    /// The interface out of the view and its covers are painted, each pixel once, and nothing under
    /// the view. Fault seen failing: a cover painted twice where two share pixels.
    #[test]
    fn nothing_is_painted_under_the_view() {
        let (_shared, mut layer) = painter();
        let area = Area::new(10, 10, 50, 40);
        let mut view = ViewPlace::new(area);
        assert!(view.cover(Area::new(0, 0, 20, 20)), "cut to the view");
        assert!(view.cover(Area::new(15, 15, 10, 10)));
        let given = painted(&mut layer, &ChangedAreas::whole(), Some(&view));
        let (held, under, over) = (holders(&given), holders(&[area]), holders(view.covers()));
        for ((held, under), over) in held.iter().zip(&under).zip(&over) {
            assert_eq!(*held, u32::from(*under == 0 || *over > 0));
        }
    }

    /// A change over the view is painted for the texture that holds its covers, which are painted
    /// whole beside it, for one made again; a change around it leaves that texture as it is, known
    /// until an image is lost or shows no view. Faults to be seen: a cover not painted whole; the
    /// texture taken for right after an image lost.
    #[test]
    fn a_texture_of_the_covers_is_known_until_it_is_left_behind() {
        let (shared, mut layer) = painter();
        let words = &shared.painted;
        let mut view = ViewPlace::new(Area::new(10, 10, 50, 40));
        let cover = Area::new(20, 20, 10, 10);
        assert!(view.cover(cover));
        let _ = painted(&mut layer, &ChangedAreas::whole(), Some(&view));
        words.covers_written.store(4, Ordering::Release);
        assert!(!image(&shared, true));
        let held = || words.covers_held.load(Ordering::Acquire);
        assert_eq!(held(), 4, "written");
        let part = Area::new(22, 22, 2, 2);
        let given = painted(&mut layer, &changes(&[part]), Some(&view));
        assert_eq!(given, [part, cover]);
        words.covers_written.store(4, Ordering::Release);
        assert!(!image(&shared, true));
        let around = Area::new(0, 0, 4, 4);
        let given = painted(&mut layer, &changes(&[around]), Some(&view));
        assert_eq!(given, [around, cover]);
        assert!(!image(&shared, true));
        assert_eq!(held(), 4, "nothing to send over the view");
        let _ = painted(&mut layer, &changes(&[around]), Some(&view));
        assert!(image(&shared, false));
        assert_eq!(held(), NO_FORM, "an image lost");
        words.covers_written.store(4, Ordering::Release);
        assert!(!image(&shared, true));
        assert_eq!(held(), 4, "sent again");
        let _ = painted(&mut layer, &ChangedAreas::none(), None);
        assert!(!image(&shared, true));
        assert_eq!(held(), NO_FORM, "no view");
    }

    /// A cover that changes its width alone is sent; the bar beside it, in the texture already, is not.
    /// Fault to be seen: every cover sent again as one moves.
    #[test]
    fn a_cover_that_moves_sends_no_other() {
        let (shared, mut layer) = painter();
        let bar = Area::new(20, 20, 10, 10);
        let over = |line: Area| {
            let mut view = ViewPlace::new(Area::new(10, 10, 50, 40));
            assert!(view.cover(bar) && view.cover(line));
            view
        };
        let _ = painted(
            &mut layer,
            &ChangedAreas::whole(),
            Some(&over(Area::new(40, 40, 8, 2))),
        );
        assert!(!image(&shared, true));
        let line = Area::new(40, 40, 6, 2);
        let given = painted(&mut layer, &ChangedAreas::none(), Some(&over(line)));
        assert_eq!(
            given,
            [line, bar, line],
            "what is sent, then the covers kept"
        );
    }

    /// The pass of the covers is new at the image that sends them, and the same at the next ones: the
    /// view under them is not drawn again. Fault to be seen: new at each image.
    #[test]
    fn covers_that_stay_keep_the_stamp_of_their_pass() {
        let (shared, mut layer) = painter();
        let mut set = PassSetBuilder::new(ContributionId(1), 1);
        let held = set.texture(
            COVERS_HELD,
            &DeclaredTextureDesc {
                extent: Extent::OutputScaled {
                    permille: PERMILLE_U32,
                },
                format: TextureFormat::Bgra8Unorm,
                mips: 1,
                layers: 1,
                samples: 1,
            },
        );
        let mut pass = set.pass(COVERS_PASS);
        let sent = CoversSend {
            shared: Arc::clone(&shared),
            to: pass.copy_to(DeclaredResource::Texture(held)).token(),
        };
        let facts = ImageFacts::default();
        let view = ViewPlace::new(Area::new(10, 10, 50, 40));
        let _ = painted(&mut layer, &ChangedAreas::whole(), Some(&view));
        shared.painted.latch();
        assert_eq!(sent.stamp(&facts), Stamp::ALWAYS, "sent");
        assert!(!image(&shared, true));
        assert_eq!(sent.stamp(&facts), HELD_STAMP, "nothing to send");
        // Around the view alone.
        let around = painted(&mut layer, &changes(&[Area::new(0, 0, 4, 4)]), Some(&view));
        assert!(around.contains(&Area::new(0, 0, 4, 4)));
        shared.painted.latch();
        assert_eq!(sent.stamp(&facts), HELD_STAMP, "the covers as they were");
    }

    /// A packet whose covers found no room is not in the output, though the rest of it is: it is sent
    /// again, and the image without them is not shown. Faults to be seen: the image taken for applied,
    /// the bar never drawn; the image shown, the bar drawn from a texture that holds nothing.
    #[test]
    fn a_packet_without_its_covers_is_sent_again() {
        let (shared, mut layer) = painter();
        let view = ViewPlace::new(Area::new(10, 10, 50, 40));
        let _ = painted(&mut layer, &ChangedAreas::whole(), Some(&view));
        shared.painted.refused.store(true, Ordering::Release);
        shared.painted.covers_refused.store(true, Ordering::Release);
        let output = layer.output.unwrap_or_else(|| panic!("an output"));
        shared
            .painted
            .holds
            .store(output.raw().to_word(), Ordering::Release);
        assert!(!shared.painted.shows(output), "without its covers");
        assert!(image(&shared, true), "another image is asked");
        assert!(shared.painted.shows(output), "the next one is");
        // A card without memory refuses them for good.
        let most = shared.painted.retries_most.load(Ordering::Relaxed);
        for _ in 1..most {
            shared.painted.covers_refused.store(true, Ordering::Release);
            assert!(!shared.painted.shows(output));
            let _ = image(&shared, true);
            // The other image in flight, whose refusal the first one took.
            let _ = image(&shared, true);
        }
        shared.painted.covers_refused.store(true, Ordering::Release);
        assert!(shared.painted.shows(output), "never frozen for good");
        shared.painted.refused.store(true, Ordering::Release);
        let again = layer.hand(
            IMAGE,
            &ChangedAreas::whole(),
            Some(&view),
            &mut |_, _, _| {},
        );
        assert_eq!(again, Handed::Taken);
        assert!(image(&shared, true));
        assert!(shared.painted.pending());
        assert!(!image(&shared, true));
        assert!(!shared.painted.pending());
    }

    /// A view that moves leaves its place to the interface, sent without being said changed; its new
    /// place is not. Fault seen failing: the place left kept on the screen.
    #[test]
    fn the_place_a_view_leaves_is_painted() {
        let (shared, mut layer) = painter();
        let first = ViewPlace::new(Area::new(0, 0, 40, 40));
        let _ = painted(&mut layer, &ChangedAreas::whole(), Some(&first));
        assert!(!image(&shared, true));
        assert_eq!(shared.view_area(), Some(first.area()));
        let second = ViewPlace::new(Area::new(20, 0, 40, 40));
        let given = painted(&mut layer, &ChangedAreas::none(), Some(&second));
        assert_eq!(given, [Area::new(0, 0, 20, 40)]);
    }

    /// At rest nothing is handed and no image is asked; an output made again asks the whole image.
    /// Fault seen failing: an image asked for no change.
    #[test]
    fn at_rest_nothing_is_handed_and_a_new_output_takes_the_whole_image() {
        let (shared, mut layer) = painter();
        let nothing = ChangedAreas::none();
        assert_eq!(
            painted(&mut layer, &nothing, None),
            [Area::of(IMAGE)],
            "the first is whole"
        );
        assert!(!image(&shared, true), "in the output: no image more");
        let handed = layer.hand(IMAGE, &nothing, None, &mut |_, _, _| panic!("nothing"));
        assert_eq!(handed, Handed::Nothing);
        assert!(!shared.painted.awaits());
        let other = [IMAGE[0] + 1, IMAGE[1]];
        let refused = layer.hand(other, &nothing, None, &mut |_, _, _| panic!("a size"));
        assert_eq!(refused, Handed::OtherSize(IMAGE));
        output(&shared, 2);
        assert!(layer.target().is_some_and(|target| target.fresh));
        assert_eq!(painted(&mut layer, &nothing, None), [Area::of(IMAGE)]);
    }

    /// An image handed and not drawn is replaced by the next one, which holds its rectangles; an
    /// image lost is asked again, a bounded number of times. Fault seen failing: the bound not read.
    #[test]
    fn an_image_lost_is_asked_again_within_the_bound() {
        let (shared, mut layer) = painter();
        let _ = painted(&mut layer, &ChangedAreas::none(), None);
        assert!(!image(&shared, true));
        let (a, b) = (Area::new(0, 0, 4, 4), Area::new(50, 50, 4, 4));
        let _ = painted(&mut layer, &changes(&[a]), None);
        assert!(!layer.ready(), "not taken yet");
        assert_eq!(painted(&mut layer, &changes(&[b]), None), [a, b]);
        let bound = PresentPaintedSettings::default().retries_most;
        for _ in 0..bound {
            assert!(image(&shared, false));
        }
        assert!(!image(&shared, false), "past the bound");
        assert!(layer.ready(), "taken");
        assert!(!layer.shown(), "never presented");
        assert!(!image(&shared, true));
        assert!(!shared.painted.pending(), "in the output");
        let handed = layer.last_handed();
        assert!(handed.is_some_and(|(number, _, texture)| {
            shared.holds_painted(texture, number) && !shared.holds_painted(texture, number + 1)
        }));
        if let Some((texture, _)) = shared.output() {
            assert!(
                shared.painted.presented(texture, (1, 4), (1, 5)),
                "another is asked"
            );
            assert!(!shared.painted.presented(texture, (1, 5), (1, 5)), "once");
            assert!(!layer.shown(), "begun before: not on the screen yet");
            // A stage opened since numbers its images from the start.
            assert!(!shared.painted.presented(texture, (2, 1), (2, 1)));
        }
        assert!(layer.shown());
        // The next painted image has a bound of its own.
        let _ = painted(&mut layer, &changes(&[a]), None);
        assert!(image(&shared, false));
    }

    /// One painter per output; the next one paints it whole. Fault seen failing: the numbers begun
    /// again, the first images of the second taken for applied.
    #[test]
    fn a_second_painter_takes_the_output_once_the_first_left() {
        let (shared, mut layer) = painter();
        for _ in 0..REMEMBERED {
            let _ = painted(&mut layer, &ChangedAreas::whole(), None);
            assert!(!image(&shared, true));
        }
        assert!(PaintedLayer::open(&shared, Box::new(|| {})).is_none());
        drop(layer);
        let mut second = PaintedLayer::open(&shared, Box::new(|| {}))
            .unwrap_or_else(|| panic!("the output free"));
        assert_eq!(
            painted(&mut second, &ChangedAreas::none(), None),
            [Area::of(IMAGE)]
        );
        shared.painted.latch();
        assert!(shared.painted.pending());
    }

    /// In the steady state, an image handed, taken and drawn allocates nothing. Fault seen failing:
    /// the packets made at each image.
    #[test]
    fn an_image_handed_allocates_nothing() {
        let (shared, mut layer) = painter();
        let changed = changes(&[Area::new(0, 0, 10, 10), Area::new(20, 20, 30, 30)]);
        let mut view = ViewPlace::new(Area::new(5, 5, 30, 30));
        assert!(view.cover(Area::new(5, 5, 8, 8)));
        let mut turn = |changed: &ChangedAreas| {
            let handed = layer.hand(IMAGE, changed, Some(&view), &mut |_, _, rows| rows.fill(1));
            assert_eq!(handed, Handed::Taken);
            let _ = image(&shared, true);
        };
        // Each packet holds a whole image once, then the rectangles of a part of it.
        for changed in [&ChangedAreas::whole(), &changed] {
            for _ in 0..PACKETS {
                turn(changed);
            }
        }
        let counted = t3dd_base::test_support::allocations_of!(|| {
            for _ in 0..REMEMBERED {
                turn(&changed);
            }
        });
        assert_eq!(counted, 0);
    }
}
