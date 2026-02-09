#![allow(non_snake_case)]

use minhook::MinHook;
use std::sync::OnceLock;
use winapi::um::winuser::{MSG, VK_F2, WM_KEYDOWN, WM_KEYUP};

#[link(name = "user32")]
extern "system" {
    pub fn PeekMessageW(
        lp_msg: *mut MSG,
        h_wnd: isize,
        w_msg_filter_min: u32,
        w_msg_filter_max: u32,
        w_remove_msg: u32,
    ) -> i32;
}

type PeekMessageWFn = unsafe extern "system" fn(*mut MSG, isize, u32, u32, u32) -> i32;

static mut ORIGINAL_PEEK_MESSAGE: OnceLock<PeekMessageWFn> = OnceLock::new();

unsafe extern "system" fn hooked_peek_message_w(
    lp_msg: *mut MSG,
    h_wnd: isize,
    w_msg_filter_min: u32,
    w_msg_filter_max: u32,
    w_remove_msg: u32,
) -> i32 {
    let result = ORIGINAL_PEEK_MESSAGE.get().unwrap()(
        lp_msg,
        h_wnd,
        w_msg_filter_min,
        w_msg_filter_max,
        w_remove_msg,
    );

    if result != 0 {
        let msg = &mut *lp_msg;

        // Detecta se a mensagem é sobre a tecla F2
        if msg.wParam == VK_F2 as usize {
            if msg.message == WM_KEYDOWN {
                // Transformamos esta mensagem EM TEMPO REAL em D
                msg.wParam = b'D' as usize;
                msg.lParam = (msg.lParam & !(0xFF << 16)) | (0x20 << 16);
                println!("F2 Pressionado -> Enviando D Down");
            } else if msg.message == WM_KEYUP {
                msg.wParam = b'D' as usize;
                msg.lParam = (msg.lParam & !(0xFF << 16)) | (0x20 << 16);
                println!("F2 Solto -> Enviando D Up");
            }
        }
    }

    result
}

pub unsafe fn setup_hooks() {

    let trampoline =
        MinHook::create_hook(PeekMessageW as _, hooked_peek_message_w as _)
            .expect("falha ao criar o hook PeekMessageW");
    let _ = ORIGINAL_PEEK_MESSAGE.set(std::mem::transmute(trampoline));


}
