//! CoreAudio's default output and its main volume and mute controls.

use std::ffi::c_void;
use std::mem::{MaybeUninit, size_of};
use std::ptr::{addr_of, null};

use block2::{Block, RcBlock};
use core_foundation::{
    base::TCFType,
    string::{CFString, CFStringRef},
};

use super::reading::DeviceError;
use super::reading_types::{Audio, OutputChoice};

const SYSTEM_OBJECT: u32 = 1;
const DEFAULT_OUTPUT: Address = Address::global(*b"dOut");
const DEVICES: Address = Address::global(*b"dev#");
const OUTPUT_STREAMS: Address = Address::output(*b"stm#");
const NAME: Address = Address::global(*b"lnam");
const VIRTUAL_VOLUME: Address = Address::output(*b"vmvc");
const MAIN_VOLUME: Address = Address::output(*b"volm");
const MUTE: Address = Address::output(*b"mute");

#[repr(C)]
struct Address {
    selector: u32,
    scope: u32,
    element: u32,
}

impl Address {
    const fn global(selector: [u8; 4]) -> Self {
        Self {
            selector: u32::from_be_bytes(selector),
            scope: u32::from_be_bytes(*b"glob"),
            element: 0,
        }
    }

    const fn output(selector: [u8; 4]) -> Self {
        Self {
            scope: u32::from_be_bytes(*b"outp"),
            ..Self::global(selector)
        }
    }
}

// CoreAudio passes a pointer to the changed addresses. The callback only
// uses the registration's identity, so it does not dereference the pointer.
type ListenerBlock = dyn Fn(u32, *const c_void);

unsafe extern "C" {
    // dispatch_get_main_queue() is an inline accessor for this static.
    static _dispatch_main_q: c_void;
}

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectHasProperty(object: u32, address: *const Address) -> u8;
    fn AudioObjectIsPropertySettable(
        object: u32,
        address: *const Address,
        settable: *mut u8,
    ) -> i32;
    fn AudioObjectGetPropertyDataSize(
        object: u32,
        address: *const Address,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: *mut u32,
    ) -> i32;
    fn AudioObjectGetPropertyData(
        object: u32,
        address: *const Address,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: *mut u32,
        data: *mut c_void,
    ) -> i32;
    fn AudioObjectSetPropertyData(
        object: u32,
        address: *const Address,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: u32,
        data: *const c_void,
    ) -> i32;
    fn AudioObjectAddPropertyListenerBlock(
        object: u32,
        address: *const Address,
        queue: *const c_void,
        listener: *mut Block<ListenerBlock>,
    ) -> i32;
    fn AudioObjectRemovePropertyListenerBlock(
        object: u32,
        address: *const Address,
        queue: *const c_void,
        listener: *mut Block<ListenerBlock>,
    ) -> i32;
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Output(u32);

impl Output {
    pub(super) fn current() -> Option<Self> {
        let id = get::<u32>(SYSTEM_OBJECT, &DEFAULT_OUTPUT)?;
        (id != 0).then_some(Self(id))
    }

    pub(super) fn matching(id: u32) -> Result<Self, DeviceError> {
        let output = Self::current().ok_or(DeviceError::NoOutput)?;
        super::reading::require_output(output.0, id)?;
        Ok(output)
    }

    fn volume_address(self) -> Option<Address> {
        // The virtual control keeps the balance of multi-channel devices. A
        // hardware main element is equivalent when no virtual one is exposed.
        [VIRTUAL_VOLUME, MAIN_VOLUME]
            .into_iter()
            .find(|address| self.has(address))
    }

    fn has(self, address: &Address) -> bool {
        // SAFETY: The address is valid for this call. A vanished device reports false.
        (unsafe { AudioObjectHasProperty(self.0, address) }) != 0
    }

    pub(super) fn read(self) -> Audio {
        let address = self.volume_address();
        let volume = address
            .as_ref()
            .and_then(|address| get::<f32>(self.0, address))
            .filter(|value| value.is_finite())
            .map(|value| (value.clamp(0.0, 1.0) * 100.0).round() as u8);
        let muted = get::<u32>(self.0, &MUTE).map(|value| value != 0);
        Audio {
            output_id: self.0,
            name: name(self.0),
            volume,
            volume_settable: volume.is_some()
                && address.is_some_and(|address| settable(self.0, &address)),
            muted,
            mute_settable: muted.is_some() && settable(self.0, &MUTE),
        }
    }

    pub(super) fn set_volume(self, volume: f32) -> Result<(), DeviceError> {
        let address = self
            .volume_address()
            .ok_or(DeviceError::NoControl("volume"))?;
        set(self.0, &address, volume, "volume")
    }

    pub(super) fn set_muted(self, muted: bool) -> Result<(), DeviceError> {
        set(self.0, &MUTE, u32::from(muted), "mute")
    }

    pub(super) fn listen(self, callback: impl Fn() + Copy + 'static) -> Vec<Listener> {
        [NAME, VIRTUAL_VOLUME, MAIN_VOLUME, MUTE]
            .into_iter()
            .filter(|address| self.has(address))
            .filter_map(|address| Listener::new(self.0, address, callback))
            .collect()
    }
}

/// Every device that can play sound, for the Volume panel's picker.
pub(super) fn outputs() -> Vec<OutputChoice> {
    let mut size = 0;
    // SAFETY: The address is valid and no qualifier is needed.
    let status =
        unsafe { AudioObjectGetPropertyDataSize(SYSTEM_OBJECT, &DEVICES, 0, null(), &mut size) };
    if status != 0 {
        return Vec::new();
    }
    let mut ids = vec![0_u32; size as usize / size_of::<u32>()];
    let mut size = (ids.len() * size_of::<u32>()) as u32;
    // SAFETY: The buffer holds `size` bytes of AudioObjectID storage.
    let status = unsafe {
        AudioObjectGetPropertyData(
            SYSTEM_OBJECT,
            &DEVICES,
            0,
            null(),
            &mut size,
            ids.as_mut_ptr().cast(),
        )
    };
    if status != 0 {
        return Vec::new();
    }
    // Devices may disappear between the two calls.
    ids.truncate(size as usize / size_of::<u32>());
    ids.into_iter()
        .filter(|&id| has_output_streams(id))
        .filter_map(|id| {
            Some(OutputChoice {
                id,
                name: name(id)?,
            })
        })
        .collect()
}

fn has_output_streams(device: u32) -> bool {
    let mut size = 0;
    // SAFETY: The address is valid and a vanished device reports an error.
    let status =
        unsafe { AudioObjectGetPropertyDataSize(device, &OUTPUT_STREAMS, 0, null(), &mut size) };
    status == 0 && size > 0
}

/// Makes `id` the default output. CoreAudio then announces the change,
/// which publishes the new output's reading to every bar.
pub(super) fn set_default_output(id: u32) -> Result<(), DeviceError> {
    if !outputs().iter().any(|output| output.id == id) {
        return Err(DeviceError::NoOutput);
    }
    set(SYSTEM_OBJECT, &DEFAULT_OUTPUT, id, "output")
}

fn name(object: u32) -> Option<String> {
    get::<CFStringRef>(object, &NAME)
        .filter(|name| !name.is_null())
        .map(|name| {
            // SAFETY: kAudioObjectPropertyName returns an owned CFString.
            unsafe { CFString::wrap_under_create_rule(name) }.to_string()
        })
}

// The only callers use the CoreAudio-declared scalar or CF pointer type for the address.
fn get<T: Copy>(object: u32, address: &Address) -> Option<T> {
    let mut value = MaybeUninit::<T>::uninit();
    let mut size = size_of::<T>() as u32;
    // SAFETY: The initialized size is the extent of the destination and no qualifier is needed.
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            address,
            0,
            null(),
            &mut size,
            value.as_mut_ptr().cast(),
        )
    };
    if status == 0 && size == size_of::<T>() as u32 {
        // SAFETY: The successful call filled the entire destination with the property's type.
        Some(unsafe { value.assume_init() })
    } else {
        None
    }
}

fn settable(object: u32, address: &Address) -> bool {
    let mut writable = 0;
    // SAFETY: Both pointers are valid for the duration of the call.
    (unsafe { AudioObjectIsPropertySettable(object, address, &mut writable) }) == 0 && writable != 0
}

fn set<T>(object: u32, address: &Address, value: T, name: &'static str) -> Result<(), DeviceError> {
    if !settable(object, address) {
        return Err(DeviceError::NoControl(name));
    }
    // SAFETY: The callers pass the CoreAudio-declared type for the address and its full size.
    let status = unsafe {
        AudioObjectSetPropertyData(
            object,
            address,
            0,
            null(),
            size_of::<T>() as u32,
            addr_of!(value).cast(),
        )
    };
    if status == 0 {
        Ok(())
    } else {
        Err(DeviceError::WriteFailed(name))
    }
}

/// Keeps exactly one registration alive, removed with the same queue and block.
pub(super) struct Listener {
    object: u32,
    address: Address,
    callback: RcBlock<ListenerBlock>,
}

impl Listener {
    pub(super) fn default_output(callback: impl Fn() + 'static) -> Option<Self> {
        Self::new(SYSTEM_OBJECT, DEFAULT_OUTPUT, callback)
    }

    fn new(object: u32, address: Address, callback: impl Fn() + 'static) -> Option<Self> {
        let callback: RcBlock<ListenerBlock> = RcBlock::new(move |_, _| callback());
        // SAFETY: The block has the CoreAudio signature and captures no borrowed data.
        // These properties dispatch asynchronously on the given main queue.
        let status = unsafe {
            AudioObjectAddPropertyListenerBlock(
                object,
                &address,
                addr_of!(_dispatch_main_q),
                RcBlock::as_ptr(&callback),
            )
        };
        (status == 0).then(|| Self {
            object,
            address,
            callback,
        })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        // SAFETY: The address, queue and block match the original registration.
        unsafe {
            AudioObjectRemovePropertyListenerBlock(
                self.object,
                &self.address,
                addr_of!(_dispatch_main_q),
                RcBlock::as_ptr(&self.callback),
            )
        };
    }
}
