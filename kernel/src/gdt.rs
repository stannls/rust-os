use spin::LazyLock;
use x86_64::{VirtAddr, instructions::tables::load_tss, registers::segmentation::{CS, DS, ES, SS, Segment}, structures::{gdt::{Descriptor, GlobalDescriptorTable, SegmentSelector}, tss::TaskStateSegment}};

pub const DOUBLE_FAULT_IST_INDEX: u16 = 0;
const INTERUPT_STACK_SIZE: usize = 4096 * 5;
const KERNEL_ENTRY_STACK_SIZE: usize = 4096 * 16;

struct Selectors {
    code: SegmentSelector,
    data: SegmentSelector,
    user_data: SegmentSelector,
    user_code: SegmentSelector,
    tss: SegmentSelector,
}

static TSS: LazyLock<TaskStateSegment> = LazyLock::new(|| {
    let mut tss = TaskStateSegment::new();
    tss.interrupt_stack_table[DOUBLE_FAULT_IST_INDEX as usize] = {
        static mut STACK: [u8; INTERUPT_STACK_SIZE] = [0; INTERUPT_STACK_SIZE];

        let stack_start = VirtAddr::from_ptr(&raw const STACK);
        let stack_end = stack_start + INTERUPT_STACK_SIZE as u64;
        stack_end
    };
    // TODO: per process allocation with guard page
    tss.privilege_stack_table[0] = {
        static mut STACK: [u8; KERNEL_ENTRY_STACK_SIZE] = [0; KERNEL_ENTRY_STACK_SIZE];
        VirtAddr::from_ptr(&raw const STACK) + KERNEL_ENTRY_STACK_SIZE as u64
    };
    tss
});

static GDT: LazyLock<(GlobalDescriptorTable, Selectors)> = LazyLock::new(|| {
    let mut gdt = GlobalDescriptorTable::new();
    let code = gdt.append(Descriptor::kernel_code_segment());
    let data = gdt.append(Descriptor::kernel_data_segment());
    let user_data = gdt.append(Descriptor::user_data_segment());
    let user_code = gdt.append(Descriptor::user_code_segment());
    let tss = gdt.append(Descriptor::tss_segment(&TSS));
    (gdt, Selectors {code, data, user_data, user_code, tss})
});

pub fn init_gdt() {
    let (gdt, selectors) = &*GDT;
    gdt.load();

    // Setup segment registers so they point to the correct GDT offsets
    unsafe {
        CS::set_reg(selectors.code);
        SS::set_reg(selectors.data);
        DS::set_reg(selectors.data);
        ES::set_reg(selectors.data);
        load_tss(selectors.tss);
    }
}

/// Returns the code and data selector for ring 3.
pub fn user_selectors() -> (SegmentSelector, SegmentSelector) {
    let selectors = &GDT.1;
    (selectors.user_code, selectors.user_data)
}
