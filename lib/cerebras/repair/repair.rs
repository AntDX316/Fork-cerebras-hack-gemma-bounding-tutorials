#![no_std]

// The host supplies disjoint input and scratch buffers in UTF-16 code units.
// Scratch has room for one closer per input character plus a closing quote.
#[no_mangle]
pub unsafe extern "C" fn closing_suffix(
    input: *const u16,
    length: usize,
    scratch: *mut u16,
) -> usize {
    let input = core::slice::from_raw_parts(input, length);
    let stack = core::slice::from_raw_parts_mut(scratch, length + 1);
    let mut depth = 0usize;
    let mut quoted = false;
    let mut escaped = false;
    for &unit in input {
        if quoted {
            if escaped {
                escaped = false;
            } else if unit == 92 {
                escaped = true;
            } else if unit == 34 {
                quoted = false;
            }
        } else {
            match unit {
                34 => quoted = true,
                123 | 91 => {
                    stack[depth] = if unit == 123 { 125 } else { 93 };
                    depth += 1;
                }
                125 | 93 => depth = depth.saturating_sub(1),
                _ => (),
            }
        }
    }
    if quoted {
        stack[depth] = 34;
        depth += 1;
    }
    stack[..depth].reverse();
    depth
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    core::arch::wasm32::unreachable()
}
