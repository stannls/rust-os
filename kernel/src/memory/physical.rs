use limine::memory_map::{Entry, EntryType};
use x86_64::{PhysAddr, structures::paging::{FrameAllocator, PhysFrame, Size4KiB}};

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
