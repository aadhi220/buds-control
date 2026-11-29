//! Windows Bluetooth: list paired devices, open an RFCOMM socket by service UUID.

use std::io;
use std::mem::{size_of, zeroed};
use std::sync::Once;

use windows_sys::core::GUID;
use windows_sys::Win32::Devices::Bluetooth::{
    BluetoothFindDeviceClose, BluetoothFindFirstDevice, BluetoothFindNextDevice, AF_BTH, BLUETOOTH_DEVICE_INFO,
    BLUETOOTH_DEVICE_SEARCH_PARAMS, BTHPROTO_RFCOMM, SOCKADDR_BTH,
};
use windows_sys::Win32::Networking::WinSock::{
    closesocket, connect, recv, send, shutdown, socket, WSAGetLastError, WSAStartup, INVALID_SOCKET, SD_BOTH,
    SOCKADDR, SOCKET, SOCKET_ERROR, SOCK_STREAM, WSADATA,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub address: u64,
    pub name: String,
    pub connected: bool,
}

pub fn format_mac(address: u64) -> String {
    let b = address.to_be_bytes();
    format!("{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}", b[2], b[3], b[4], b[5], b[6], b[7])
}

pub fn paired_devices() -> Vec<Device> {
    let mut out = Vec::new();
    unsafe {
        let mut params: BLUETOOTH_DEVICE_SEARCH_PARAMS = zeroed();
        params.dwSize = size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32;
        params.fReturnAuthenticated = 1;
        params.fReturnRemembered = 1;
        params.fReturnConnected = 1;
        let mut info: BLUETOOTH_DEVICE_INFO = zeroed();
        info.dwSize = size_of::<BLUETOOTH_DEVICE_INFO>() as u32;
        let handle = BluetoothFindFirstDevice(&params, &mut info);
        if handle.is_null() {
            return out;
        }
        loop {
            let len = info.szName.iter().position(|&c| c == 0).unwrap_or(info.szName.len());
            out.push(Device {
                address: info.Address.Anonymous.ullLong,
                name: String::from_utf16_lossy(&info.szName[..len]),
                connected: info.fConnected != 0,
            });
            if BluetoothFindNextDevice(handle, &mut info) == 0 {
                break;
            }
        }
        BluetoothFindDeviceClose(handle);
    }
    out
}

/// The paired realme/OPPO/OnePlus buds, preferring `preferred` and then a connected one.
pub fn find_buds(preferred: Option<u64>) -> Option<Device> {
    let devices = paired_devices();
    if let Some(addr) = preferred {
        if let Some(d) = devices.iter().find(|d| d.address == addr) {
            return Some(d.clone());
        }
    }
    let mut candidates: Vec<Device> = devices
        .into_iter()
        .filter(|d| {
            let n = d.name.to_lowercase();
            n.starts_with("realme buds") || n.starts_with("oppo enco") || n.starts_with("oneplus buds")
        })
        .collect();
    candidates.sort_by_key(|d| !d.connected);
    candidates.into_iter().next()
}

fn winsock_init() {
    static INIT: Once = Once::new();
    INIT.call_once(|| unsafe {
        let mut data: WSADATA = zeroed();
        WSAStartup(0x0202, &mut data);
    });
}

fn last_error(what: &str) -> io::Error {
    let code = unsafe { WSAGetLastError() };
    io::Error::new(io::ErrorKind::Other, format!("{what} failed (WSA error {code})"))
}

/// A connected RFCOMM stream. `shutdown` may be called from another thread to unblock `recv`.
pub struct RfcommSocket(SOCKET);

// SOCKET is a kernel handle; Winsock allows send/recv/shutdown on it from different threads.
unsafe impl Send for RfcommSocket {}
unsafe impl Sync for RfcommSocket {}

impl RfcommSocket {
    /// Connect to a service by UUID; Windows does the SDP lookup for the channel.
    pub fn connect(address: u64, service: u128) -> io::Result<Self> {
        winsock_init();
        unsafe {
            let s = socket(AF_BTH as i32, SOCK_STREAM, BTHPROTO_RFCOMM as i32);
            if s == INVALID_SOCKET {
                return Err(last_error("socket"));
            }
            let mut addr: SOCKADDR_BTH = zeroed();
            addr.addressFamily = AF_BTH;
            addr.btAddr = address;
            addr.serviceClassId = GUID::from_u128(service);
            addr.port = 0;
            if connect(s, &addr as *const SOCKADDR_BTH as *const SOCKADDR, size_of::<SOCKADDR_BTH>() as i32)
                == SOCKET_ERROR
            {
                let err = last_error("RFCOMM connect");
                closesocket(s);
                return Err(err);
            }
            Ok(Self(s))
        }
    }

    pub fn send_all(&self, mut data: &[u8]) -> io::Result<()> {
        while !data.is_empty() {
            let n = unsafe { send(self.0, data.as_ptr(), data.len() as i32, 0) };
            if n == SOCKET_ERROR {
                return Err(last_error("send"));
            }
            data = &data[n as usize..];
        }
        Ok(())
    }

    /// Blocks until data arrives. Ok(0) means the device closed the link.
    pub fn recv(&self, buf: &mut [u8]) -> io::Result<usize> {
        let n = unsafe { recv(self.0, buf.as_mut_ptr(), buf.len() as i32, 0) };
        if n == SOCKET_ERROR {
            return Err(last_error("recv"));
        }
        Ok(n as usize)
    }

    pub fn shutdown(&self) {
        unsafe {
            shutdown(self.0, SD_BOTH);
        }
    }
}

impl Drop for RfcommSocket {
    fn drop(&mut self) {
        unsafe {
            closesocket(self.0);
        }
    }
}
