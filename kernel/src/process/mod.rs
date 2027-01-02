use x86_64::{VirtAddr, registers::rflags::RFlags, structures::{idt::InterruptStackFrame, paging::PageTableFlags}};
use crate::{gdt, memory::{FRAME_ALLOCATOR, MAPPER, user::map_user_page}};

const USER_CODE: u64 = 0x40_0000;
const USER_STACK_TOP: u64 = 0x80_0000;

/// Switches to ring 3 and continues at `entry`.
///
/// # Safety
///
/// `entry` and the stack below `stack_top` must be mapped for user mode.
unsafe fn enter_user_mode(entry: VirtAddr, stack_top: VirtAddr) -> ! {
    let (code, data) = gdt::user_selectors();
    let frame = InterruptStackFrame::new(entry, code, RFlags::INTERRUPT_FLAG, stack_top, data);
    unsafe { frame.iretq() }
}

pub fn run_test_program() -> ! {
    let program = [0xeb, 0xfe]; // jmp $

    {
        // Always lock MAPPER first, see its documentation
        let mut mapper = MAPPER.lock();
        let mapper = mapper.as_mut().expect("memory is not initialized");
        let mut allocator = FRAME_ALLOCATOR.lock();
        let allocator = allocator.as_mut().expect("memory is not initialized");

        map_user_page(mapper, allocator, VirtAddr::new(USER_CODE), &program, PageTableFlags::empty());
        map_user_page(
            mapper,
            allocator,
            VirtAddr::new(USER_STACK_TOP - 4096),
            &[],
            PageTableFlags::WRITABLE | PageTableFlags::NO_EXECUTE,
        );
    } // the locks must be released here, since enter_user_mode never returns

    // SAFETY: both addresses were just mapped for user mode
    unsafe { enter_user_mode(VirtAddr::new(USER_CODE), VirtAddr::new(USER_STACK_TOP)) }
}
