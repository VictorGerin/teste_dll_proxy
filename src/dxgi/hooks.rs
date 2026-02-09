#![allow(non_snake_case)]

use crate::dxgi::ffi::{CreateDXGIFactory1, CreateDXGIFactory2, VirtualProtect};
use super::ffi::{
    CreateDXGIFactory, CreateDXGIFactoryFn, CreateDXGIFactory2Fn, GetDescFn, PresentFn, ReleaseFn,
};
use super::structs::DXGI_ADAPTER_DESC;
use libc::uint32_t;
use minhook::MinHook;
use winapi::ctypes::c_void;
use winapi::shared::windef::HWND;
use std::mem::transmute;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::OnceLock;
use winapi::shared::guiddef::REFIID;
use winapi::um::winuser;
use winapi::um::wingdi;

static mut ORIGINAL_CREATE_DXGIFACTORY: OnceLock<CreateDXGIFactoryFn> = OnceLock::new();
static mut ORIGINAL_CREATE_DXGIFACTORY1: OnceLock<CreateDXGIFactoryFn> = OnceLock::new();
static mut ORIGINAL_CREATE_DXGIFACTORY2: OnceLock<CreateDXGIFactory2Fn> = OnceLock::new();

static mut ORIGINAL_QUERY_INTERFACE: OnceLock<QueryInterfaceFn> = OnceLock::new();
static mut ORIGINAL_CREATE_SWAPCHAIN: OnceLock<CreateSwapChainFn> = OnceLock::new();
static mut ORIGINAL_CREATE_SWAPCHAIN_FOR_HWND: OnceLock<CreateSwapChainForHwndFn> = OnceLock::new();
static mut ORIGINAL_CREATE_SWAPCHAIN_FOR_COMP: OnceLock<CreateSwapChainForCompFn> = OnceLock::new();
static mut ORIGINAL_PRESENT: OnceLock<PresentFn> = OnceLock::new();
static mut ORIGINAL_PRESENT1: OnceLock<Present1Fn> = OnceLock::new();

static SQUARE_POS_X: AtomicI32 = AtomicI32::new(100);
static mut SAVED_HWND: Option<*mut c_void> = None;

type QueryInterfaceFn = unsafe extern "system" fn(this: *mut c_void, riid: REFIID, ppv: *mut *mut c_void) -> i32;
type CreateSwapChainFn = unsafe extern "system" fn(this: *mut c_void, p_device: *mut c_void, p_desc: *mut c_void, pp_swap_chain: *mut *mut c_void) -> i32;

type CreateSwapChainForHwndFn = unsafe extern "system" fn(
    this: *mut c_void,
    pDevice: *mut c_void,
    hWnd: *mut c_void,
    pDesc: *mut c_void,
    pFullscreenDesc: *mut c_void,
    pRestrictToOutput: *mut c_void,
    ppSwapChain: *mut *mut c_void
) -> i32;

type CreateSwapChainForCompFn = unsafe extern "system" fn(this: *mut c_void, p_device: *mut c_void, p_desc: *mut c_void, p_restrict_to_output: *mut c_void, pp_swap_chain: *mut *mut c_void) -> i32;
type Present1Fn = unsafe extern "system" fn(this: *mut c_void, sync_interval: u32, flags: u32, p_present_parameters: *const c_void) -> i32;

unsafe fn apply_vtable_hook(slot: *mut *mut usize, hook: *mut usize, original_storage: &mut OnceLock<usize>) {
    let current = *slot;
    if current as usize == hook as usize { return; }
    
    if original_storage.get().is_none() {
        let _ = (original_storage as *mut OnceLock<usize>).as_mut().unwrap().set(current as usize);
    }

    let mut old: u32 = 0;
    if VirtualProtect(slot as _, 8, 0x40, &mut old) != 0 {
        *slot = hook;
        VirtualProtect(slot as _, 8, old, &mut old);
    }
}

unsafe extern "system" fn hooked_query_interface(this: *mut c_void, riid: REFIID, ppv: *mut *mut c_void) -> i32 {
    let QueryInterfaceFn = ORIGINAL_QUERY_INTERFACE.get().expect("QI original not set");
    let hr = QueryInterfaceFn(this, riid, ppv);
    println!("[DXGI] QueryInterface");
    hr
}

unsafe extern "system" fn hooked_create_swap_chain(this: *mut c_void, p_dev: *mut c_void, p_desc: *mut c_void, pp_sc: *mut *mut c_void) -> i32 {
    let original: CreateSwapChainFn = std::mem::transmute(*ORIGINAL_CREATE_SWAPCHAIN.get().unwrap());
    let hr = original(this, p_dev, p_desc, pp_sc);
    println!("[DXGI] CreateSwapChain");
    hr
}
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11RenderTargetView};
use winapi::um::d3d11::{
    D3D11_RENDER_TARGET_VIEW_DESC, ID3D11DeviceContext,
    ID3D11Resource, ID3D11Texture2D
};
use winapi::shared::dxgi::IDXGISwapChain;
use winapi::shared::dxgi1_2::IDXGISwapChain1;
use winapi::Interface; // Para o método uuidof

// Armazenam o estado do D3D11 para não recriar a cada frame
static mut D3D11_DEVICE: *mut ID3D11Device = std::ptr::null_mut();
static mut D3D11_CONTEXT: *mut ID3D11DeviceContext = std::ptr::null_mut();
static mut D3D11_RTV: *mut ID3D11RenderTargetView = std::ptr::null_mut();
static mut INIT_DONE: bool = false;

use imgui::{Context, DrawData};
use imgui_dx11_renderer::Renderer;
use std::sync::Mutex;

static mut IMGUI_CONTEXT: Option<Context> = None;
static mut IMGUI_RENDERER: Option<Renderer> = None;

unsafe extern "system" fn hook_present(
    this: *mut c_void,
    sync_interval: u32,
    flags: u32,
    p_present_parameters: *const c_void
) -> i32 {
    
    let swap_chain = this as *mut winapi::shared::dxgi1_2::IDXGISwapChain1;

    // --- 1. Inicialização Única (Lazy Init) ---
    if !INIT_DONE {
        // A. Pegar o Device a partir do SwapChain
        let mut device: *mut ID3D11Device = std::ptr::null_mut();
        let hr = (*swap_chain).GetDevice(
            &winapi::um::d3d11::ID3D11Device::uuidof(), 
            &mut device as *mut *mut _ as *mut *mut c_void
        );

        println!("[DXGI] present -> device: {:?}, hr: {:08X?}", device, hr);

        if hr >= 0 && !device.is_null() {
            D3D11_DEVICE = device;
            
            // B. Pegar o Contexto Imediato (quem desenha)
            (*device).GetImmediateContext();

            // C. Pegar o BackBuffer (a textura que vai pra tela)
            let mut back_buffer: *mut ID3D11Texture2D = std::ptr::null_mut();
            (*swap_chain).GetBuffer(
                0, 
                &ID3D11Texture2D::uuidof(), 
                &mut back_buffer as *mut *mut _ as *mut *mut c_void
            );

            // D. Criar o RenderTargetView (RTV) para podermos pintar nessa textura

            // pub unsafe fn CreateRenderTargetView<P0>(
            //     &self,
            //     presource: P0,
            //     pdesc: Option<*const D3D11_RENDER_TARGET_VIEW_DESC>,
            //     pprtview: Option<*mut Option<ID3D11RenderTargetView>>
            // ) -> windows_core::Result<()>

            let mut rtv_slot: Option<ID3D11RenderTargetView> = Some(D3D11_RTV);

            // Passo 2: Pegue o ponteiro mutável para esse slot (*mut Option<...>)
            let ptr_para_slot: *mut Option<ID3D11RenderTargetView> = &mut rtv_slot;
            
            // Passo 3: Envolva o ponteiro no Option final (Option<*mut ...>)
            let resultado: Option<*mut Option<ID3D11RenderTargetView>> = Some(ptr_para_slot);

            if !back_buffer.is_null() {
                (*device).CreateRenderTargetView(
                    back_buffer as *mut ID3D11Resource, 
                    None, // NULL cria uma view padrão
                    resultado
                );
                (*back_buffer).Release(); // Solta a referência da textura, o RTV segura ela agora
            }
            
            INIT_DONE = true;
            println!("[DXGI] D3D11 Inicializado com Sucesso!");
        }
    }


    // ... (Sua lógica de pegar o Device e Context igual antes) ...
    // Supondo que você já tem: D3D11_DEVICE, D3D11_CONTEXT e D3D11_RTV

    //println!("[DXGI] !D3D11_DEVICE.is_null() {:?} \t !D3D11_CONTEXT.is_null() {:?}", !D3D11_DEVICE.is_null(), !D3D11_CONTEXT.is_null());
    if !D3D11_DEVICE.is_null() && !D3D11_CONTEXT.is_null() {
        
        // --- 1. Inicialização do ImGui (Roda uma vez) ---
        if IMGUI_CONTEXT.is_none() {
            let mut imgui = Context::create();
            imgui.set_ini_filename(None); // Não criar arquivo .ini no jogo

            // Configura o renderizador DX11 passando os ponteiros crus (unsafe)
            // O renderer precisa assumir ownership ou usar referências. 
            // Nota: imgui-dx11-renderer espera objetos D3D11 do crate 'winapi' ou 'windows'.
            // Pode ser necessário adaptar dependendo da versão da lib.
            let renderer = Renderer::new(
                &mut imgui,
                std::mem::transmute(&D3D11_DEVICE)   // Transmuta &*mut para &ID3D11Device
            ).expect("Falha ao criar renderer ImGui");
            
            IMGUI_CONTEXT = Some(imgui);
            IMGUI_RENDERER = Some(renderer);
            println!("[ImGui] Inicializado!");
        }

        // --- 2. Desenho do Frame ---
        if let Some(imgui) = &mut IMGUI_CONTEXT {
            if let Some(renderer) = &mut IMGUI_RENDERER {
                
                // Inicia o frame do ImGui
                let ui = imgui.frame();

                {
                    // AQUI DESENHAMOS O QUADRADO!
                    // Usamos o "BackgroundDrawList" para desenhar atrás das janelas do ImGui, mas na frente do jogo.
                    let draw_list = ui.get_background_draw_list();
                    
                    draw_list.add_rect(
                        [100.0, 100.0], // Canto superior esquerdo (x, y)
                        [200.0, 200.0], // Canto inferior direito
                        [1.0, 0.0, 0.0, 1.0] // Cor Vermelha (R, G, B, A)
                    ).filled(true).build();
                }

                // Renderiza a geometria do ImGui
                let draw_data = ui.render();
                
                // Define o Render Target (Onde vamos desenhar)
                (*D3D11_CONTEXT).OMSetRenderTargets(1, &D3D11_RTV, std::ptr::null_mut());
                
                // Manda o renderizador desenhar os comandos do ImGui no contexto DX11
                renderer.render(draw_data).expect("Falha ao renderizar ImGui");
            }
        }
    }

    // Chama o original
    let original: Present1Fn = std::mem::transmute(*ORIGINAL_PRESENT.get().unwrap());
    original(this, sync_interval, flags, p_present_parameters)
}


unsafe extern "system" fn hooked_create_swap_chain_for_hwnd(
    this: *mut c_void,
    pDevice: *mut c_void,
    hWnd: *mut c_void,
    pDesc: *mut c_void,
    pFullscreenDesc: *mut c_void,
    pRestrictToOutput: *mut c_void,
    ppSwapChain: *mut *mut c_void
) -> i32 {

    if !hWnd.is_null() {
        SAVED_HWND = Some(hWnd);
        println!("[DXGI] HWND capturado: {:p}", hWnd);
    }
    let original: CreateSwapChainForHwndFn = std::mem::transmute(*ORIGINAL_CREATE_SWAPCHAIN_FOR_HWND.get().unwrap());
    let hr = original(this, pDevice, hWnd, pDesc, pFullscreenDesc, pRestrictToOutput, ppSwapChain);
    println!("[DXGI] CreateSwapChainForHwnd");
    
    if hr == 0 && !ppSwapChain.is_null() && !(*ppSwapChain).is_null() {
        println!("[DXGI] CreateSwapChainForHwnd -> pSwapChain: {:?}", *ppSwapChain);

        // 1. Pegue a instância
        let instance = *ppSwapChain; 

        // 2. O primeiro elemento da instância é o ponteiro para a vTable
        let vtable_ptr = *(instance as *mut *mut *mut usize);


        apply_vtable_hook(
            vtable_ptr.add(8),
            hook_present as *mut usize,
            std::mem::transmute(&mut ORIGINAL_PRESENT)
        );

        println!("[DXGI] CreateSwapChainForHwnd -> updated vtable");
    }

    hr
}

unsafe extern "system" fn hooked_create_swap_chain_for_comp(this: *mut c_void, p_dev: *mut c_void, p_desc: *mut c_void, p_restr: *mut c_void, pp_sc: *mut *mut c_void) -> i32 {
    let original: CreateSwapChainForCompFn = std::mem::transmute(*ORIGINAL_CREATE_SWAPCHAIN_FOR_COMP.get().unwrap());
    let hr = original(this, p_dev, p_desc, p_restr, pp_sc);
    println!("[DXGI] CreateSwapChainForCompFn");
    hr
}

unsafe fn hook_factory_vtable(factory: *mut c_void) {
    let vtable = *(factory as *mut *mut *mut usize);

    let data: [(usize, *mut usize, &mut OnceLock<usize>); _] = [
        (0, hooked_query_interface as *mut usize, std::mem::transmute(&mut ORIGINAL_QUERY_INTERFACE)),
        (10, hooked_create_swap_chain as *mut usize, std::mem::transmute(&mut ORIGINAL_CREATE_SWAPCHAIN)),
        (15, hooked_create_swap_chain_for_hwnd as *mut usize, std::mem::transmute(&mut ORIGINAL_CREATE_SWAPCHAIN_FOR_HWND)),
        (22, hooked_create_swap_chain_for_comp as *mut usize, std::mem::transmute(&mut ORIGINAL_CREATE_SWAPCHAIN_FOR_COMP))
    ];

    for (index,hook,  store_fn) in data {
        apply_vtable_hook(
            vtable.add(index),
            hook,
            store_fn
        );
    }
    

}

unsafe extern "system" fn hooked_create_DXGI_factory_generic(riid: REFIID, ppfactory: *mut *mut c_void) -> i32 {

    println!("[DXGI] CreateDXGIFactory ppfactory: {ppfactory:?}");

    let CreateDXGIFactory1 = ORIGINAL_CREATE_DXGIFACTORY.get().expect("Original Factory not set");
    let hr = CreateDXGIFactory1(riid, ppfactory);
    if hr == 0 && !ppfactory.is_null() && !(*ppfactory).is_null() {
        hook_factory_vtable(*ppfactory);
    }
    hr
}

unsafe extern "system" fn hooked_create_DXGI_factory2(flags: u32, riid: REFIID, ppfactory: *mut *mut c_void) -> i32 {

    println!("[DXGI] CreateDXGIFactory2 ppfactory: {ppfactory:?}\tflags: {flags:?}");

    let original = ORIGINAL_CREATE_DXGIFACTORY2.get().expect("Original Factory2 not set");
    let hr = original(flags, riid, ppfactory);
    if hr == 0 && !ppfactory.is_null() && !(*ppfactory).is_null() {
        hook_factory_vtable(*ppfactory);
    }
    hr
}

pub unsafe fn setup_dxgi_hooks() {

    println!("[DXGI] Init d3d hooks");

    if let Ok(t) = MinHook::create_hook(CreateDXGIFactory as _, hooked_create_DXGI_factory_generic as _) {
        let _ = ORIGINAL_CREATE_DXGIFACTORY.set(std::mem::transmute(t));
        let _ = MinHook::enable_hook(CreateDXGIFactory as _);
    }
    // if let Ok(t) = MinHook::create_hook(CreateDXGIFactory1 as _, hooked_create_DXGI_factory_generic as _) {
    //     let _ = ORIGINAL_CREATE_DXGIFACTORY1.set(std::mem::transmute(t));
    //     let _ = MinHook::enable_hook(CreateDXGIFactory1 as _);
    // }
    // if let Ok(t) = MinHook::create_hook(CreateDXGIFactory2 as _, hooked_create_DXGI_factory2 as _) {
    //     let _ = ORIGINAL_CREATE_DXGIFACTORY2.set(std::mem::transmute(t));
    //     let _ = MinHook::enable_hook(CreateDXGIFactory2 as _);
    // }
}
