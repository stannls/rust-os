use alloc::vec::Vec;
use bitvec::{order::Lsb0, vec::BitVec};
use limine::memory_map::{Entry, EntryType};
use x86_64::{PhysAddr, structures::paging::{FrameAllocator, FrameDeallocator, PhysFrame, Size4KiB}};

pub struct BumpFrameAllocator {
    entries: &'static [&'static Entry],
    region: usize, // current memory map entry
    offset: u64,   // next free byte within it
}

impl BumpFrameAllocator {
    /// Creates an allocator that hands out all usable frames in `entries`.
    ///
    /// # Safety
    ///
    /// `entries` must be a valid memory map, and the frames in its usable regions must not be in use
    /// or handed out by anything else. In particular, only create one allocator per memory map.
    ///
    /// # Panics
    ///
    /// Panics if `entries` contains no usable region.
    pub unsafe fn new(entries: &'static [&'static Entry]) -> Self {
        let region = entries.iter()
            .position(|e| e.entry_type == EntryType::USABLE)
            .expect("Memory map contains no usable memory");

        Self { entries, region, offset: 0 }
    }
}

// SAFETY: only returns frames from usable regions, and each one only once
unsafe impl FrameAllocator<Size4KiB> for BumpFrameAllocator {
    fn allocate_frame(&mut self) -> Option<PhysFrame> {
        while let Some(entry) = self.entries.get(self.region) {
            if entry.entry_type == EntryType::USABLE && self.offset < entry.length {
                let addr = PhysAddr::new(entry.base + self.offset);
                self.offset += 4096;
                return Some(PhysFrame::containing_address(addr));
            }
            self.region += 1;
            self.offset = 0;
        }
        None
    }
}

#[derive(Debug)]
struct MemoryZone {
    bitmap: BitVec<u64, Lsb0>,
    start: PhysAddr,
}

impl MemoryZone {
    fn index_of(&self, frame: PhysFrame) -> Option<usize> {
        let offset = frame.start_address().as_u64().checked_sub(self.start.as_u64())?;
        let index = (offset / 4096) as usize;
        (index < self.bitmap.len()).then_some(index)
    }
}

pub struct BitmapFrameAllocator {
    zones: Vec<MemoryZone>,
}

impl BitmapFrameAllocator {
    pub unsafe fn new(bump: BumpFrameAllocator) -> Self {
        let zones = bump.entries.iter()
            .enumerate()
            .filter(|(_, e)| matches!(e.entry_type, EntryType::USABLE | EntryType::BOOTLOADER_RECLAIMABLE))
            .map(|(i, e)| {
                let frames = (e.length / 4096) as usize;
                // The bump allocator hands out usable frames in order, so the used ones are always at
                // the start
                let used = if e.entry_type != EntryType::USABLE || i > bump.region {
                    0
                } else if i == bump.region {
                    (bump.offset / 4096) as usize
                } else {
                    frames
                };

                let mut bitmap = BitVec::repeat(false, frames);
                bitmap[..used].fill(true);
                MemoryZone { bitmap, start: PhysAddr::new(e.base) }
            })
            .collect();

        Self { zones }
    }

    /// # Panics
    ///
    /// Panics if `frame` is already free or not part of any zone.
    fn mark_free(&mut self, frame: PhysFrame) {
        for zone in &mut self.zones {
            if let Some(index) = zone.index_of(frame) {
                assert!(zone.bitmap.replace(index, false), "frame is already free");
                return;
            }
        }
        panic!("frame is not managed by this allocator");
    }
}

// SAFETY: only returns frames marked as free, and marks them as used
unsafe impl FrameAllocator<Size4KiB> for BitmapFrameAllocator {
    fn allocate_frame(&mut self) -> Option<PhysFrame> {
        for zone in self.zones.iter_mut() {
            if let Some(index) = zone.bitmap.first_zero() {
                zone.bitmap.set(index, true);
                return Some(PhysFrame::containing_address(zone.start + (index * 4096) as u64));
            }
        }
        None
    }
}

impl FrameDeallocator<Size4KiB> for BitmapFrameAllocator {
    unsafe fn deallocate_frame(&mut self, frame: PhysFrame) {
        self.mark_free(frame);
    }
}
