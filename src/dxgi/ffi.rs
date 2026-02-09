#![allow(non_snake_case)]

use super::structs::{DXGI_ADAPTER_DESC, GUID};
use winapi::ctypes::c_void;
use winapi::shared::guiddef::REFIID;
use winapi::um::winnt::BOOLEAN;

pub type PageProtectionFlags = u32;


#[link(name = "dxgi")]
extern "system" {
    pub fn CreateDXGIFactory(
        riid: *const GUID,
        ppFactory: *mut *mut c_void,
    ) -> i32;
    pub fn CreateDXGIFactory1(
        riid: *const GUID,
        ppFactory: *mut *mut c_void,
    ) -> i32;
    pub fn CreateDXGIFactory2(
        flags: u32,
        riid: *const GUID,
        ppFactory: *mut *mut c_void,
    ) -> i32;
}

pub type CreateDXGIFactoryFn =
    unsafe extern "system" fn(riid: REFIID, ppfactory: *mut *mut c_void) -> i32;

pub type CreateDXGIFactory2Fn =
    unsafe extern "system" fn(flags: u32, riid: REFIID, ppfactory: *mut *mut c_void) -> i32;

pub type GetDescFn =
    unsafe extern "system" fn(this: *mut c_void, desc: *mut DXGI_ADAPTER_DESC) -> i32;

pub type ReleaseFn = unsafe extern "system" fn(this: *mut c_void) -> u32;

// HRESULT Present(UINT, UINT)
pub type PresentFn = unsafe extern "system" fn(
    this: *mut c_void,
    sync_interval: u32,
    flags: u32,
) -> i32;


#[link(name = "dxgi")]
unsafe extern "system" {
    pub unsafe fn VirtualProtect (
        lpaddress : *const core::ffi::c_void,
        dwsize : usize,
        flnewprotect : PageProtectionFlags,
        lpfloldprotect : *mut PageProtectionFlags
    ) -> BOOLEAN;
}