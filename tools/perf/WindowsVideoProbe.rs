//! Enumerate Windows Media Foundation video transforms without capturing or
//! opening a device. Registration is only a prerequisite, not a benchmark.
use std::{ffi::c_void, ptr};

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

impl Guid {
    const fn from_u128(value: u128) -> Self {
        Self(
            (value >> 96) as u32,
            (value >> 80) as u16,
            (value >> 64) as u16,
            (value as u64).to_be_bytes(),
        )
    }

    const fn fourcc(value: [u8; 4]) -> Self {
        Self(u32::from_le_bytes(value), 0, 16, 0x8000_00aa_0038_9b71u64.to_be_bytes())
    }
}

#[repr(C)]
struct MediaType {
    major: Guid,
    subtype: Guid,
}

#[repr(C)]
struct Unknown {
    vtable: *const Vtable,
}

#[repr(C)]
struct Vtable {
    query: unsafe extern "system" fn(*mut Unknown, *const Guid, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut Unknown) -> u32,
    release: unsafe extern "system" fn(*mut Unknown) -> u32,
}

const ENCODER: Guid = Guid::from_u128(0xf79eac7d_e545_4387_bdee_d647d7bde42a);
const DECODER: Guid = Guid::from_u128(0xd6c02d4b_6833_45b4_971a_05a4b04bab91);
const MF_VERSION: u32 = 0x0002_0070;
const MFSTARTUP_LITE: u32 = 1;
const SOFTWARE: u32 = 1 | 2; // synchronous + asynchronous software MFTs
const HARDWARE: u32 = 4;

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, flags: u32) -> i32;
    fn CoUninitialize();
    fn CoTaskMemFree(memory: *mut c_void);
}

#[link(name = "mfplat")]
unsafe extern "system" {
    fn MFStartup(version: u32, flags: u32) -> i32;
    fn MFShutdown() -> i32;
    fn MFTEnumEx(
        category: Guid,
        flags: u32,
        input: *const MediaType,
        output: *const MediaType,
        activates: *mut *mut *mut Unknown,
        count: *mut u32,
    ) -> i32;
}

struct Foundation;

impl Foundation {
    fn start() -> Result<Self, (&'static str, i32)> {
        unsafe {
            let hr = CoInitializeEx(ptr::null_mut(), 0);
            if hr < 0 {
                return Err(("CoInitializeEx", hr));
            }
            let hr = MFStartup(MF_VERSION, MFSTARTUP_LITE);
            if hr < 0 {
                CoUninitialize();
                return Err(("MFStartup", hr));
            }
        }
        Ok(Self)
    }
}

impl Drop for Foundation {
    fn drop(&mut self) {
        unsafe {
            MFShutdown();
            CoUninitialize();
        }
    }
}

fn count(encode: bool, flags: u32, kind: [u8; 4]) -> Result<u32, (&'static str, i32)> {
    let media = MediaType { major: Guid::fourcc(*b"vids"), subtype: Guid::fourcc(kind) };
    let (category, input, output) = if encode {
        (ENCODER, ptr::null(), &media as *const _)
    } else {
        (DECODER, &media as *const _, ptr::null())
    };
    let mut list = ptr::null_mut();
    let mut len = 0;
    // The returned array is COM-allocated; each activation entry also owns
    // one reference. Do not instantiate any encoder or decoder here.
    unsafe {
        let hr = MFTEnumEx(category, flags, input, output, &mut list, &mut len);
        if hr < 0 {
            return Err(("MFTEnumEx", hr));
        }
        if !list.is_null() {
            for index in 0..len as usize {
                let entry = *list.add(index);
                if !entry.is_null() {
                    ((*(*entry).vtable).release)(entry);
                }
            }
            CoTaskMemFree(list.cast());
        }
    }
    Ok(len)
}

fn run() -> Result<(), (&'static str, i32)> {
    let _foundation = Foundation::start()?;
    println!("registered transforms only; capture and throughput not tested");
    println!("codec  hw_encode hw_decode sw_encode sw_decode");
    for (label, kind) in [("H264", *b"H264"), ("HEVC", *b"HEVC"), ("AV1", *b"AV01"), ("VP9", *b"VP90")] {
        println!("{label:5} {:10} {:9} {:9} {:9}",
            count(true, HARDWARE, kind)?, count(false, HARDWARE, kind)?,
            count(true, SOFTWARE, kind)?, count(false, SOFTWARE, kind)?);
    }
    Ok(())
}

fn main() {
    if let Err((api, hr)) = run() {
        eprintln!("{api}: HRESULT 0x{:08x}", hr as u32);
        std::process::exit(1);
    }
}
