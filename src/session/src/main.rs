//! Keeps the wallpaper right when the screen changes size (as VirtualBox does
//! whenever its window is resized). Waits on the X server, so it uses no CPU.
use std::process::Command;
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::{randr::ConnectionExt as _, randr::NotifyMask};

fn paint() {
    let _ = Command::new("/usr/lib/orlithen/wallpaper").status();
}

/// Looks for missing drivers at login, then again whenever a USB device appears.
/// The kernel announces devices on a netlink socket, so this sleeps in between.
fn watch_devices() {
    let check = || {
        let _ = Command::new("orlithen-drivers").arg("check").status();
    };
    std::thread::sleep(Duration::from_secs(12));
    check();
    // SAFETY: plain socket calls with a zeroed, correctly sized address.
    let fd = unsafe {
        let fd = libc::socket(libc::AF_NETLINK, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, libc::NETLINK_KOBJECT_UEVENT);
        let mut a: libc::sockaddr_nl = std::mem::zeroed();
        a.nl_family = libc::AF_NETLINK as u16;
        a.nl_groups = 1;
        if fd < 0 || libc::bind(fd, (&raw const a).cast(), std::mem::size_of_val(&a) as u32) != 0 {
            return;
        }
        fd
    };
    let mut buf = [0u8; 8192];
    let mut read = |flags| {
        // SAFETY: buf is valid for its whole length.
        let n = unsafe { libc::recv(fd, buf.as_mut_ptr().cast(), buf.len(), flags) };
        (n > 0).then(|| new_usb_device(&buf[..n as usize]))
    };
    loop {
        match read(0) {
            Some(true) => {
                // Let its driver settle, and treat a dock full of devices as one event.
                std::thread::sleep(Duration::from_secs(4));
                while read(libc::MSG_DONTWAIT).is_some() {}
                // A mouse that was just plugged in starts with default settings.
                let _ = Command::new("/usr/lib/orlithen/mouse").status();
                check();
            }
            Some(false) => {}
            None => std::thread::sleep(Duration::from_secs(1)),
        }
    }
}

fn new_usb_device(msg: &[u8]) -> bool {
    let has = |w: &[u8]| msg.split(|b| *b == 0).any(|f| f == w);
    has(b"ACTION=add") && has(b"SUBSYSTEM=usb") && has(b"DEVTYPE=usb_device")
}

#[test]
fn uevents() {
    assert!(new_usb_device(b"add@/devices/x\0ACTION=add\0DEVPATH=/x\0SUBSYSTEM=usb\0DEVTYPE=usb_device\0"));
    assert!(!new_usb_device(b"remove@/devices/x\0ACTION=remove\0SUBSYSTEM=usb\0DEVTYPE=usb_device\0"));
    assert!(!new_usb_device(b"add@/devices/x\0ACTION=add\0SUBSYSTEM=usb\0DEVTYPE=usb_interface\0"));
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    paint();
    std::thread::spawn(watch_devices);
    // Asks if there are updates. The check itself makes sure that's once a day at most.
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(120));
        loop {
            let _ = Command::new("orlithen-software").arg("check").status();
            std::thread::sleep(Duration::from_secs(3 * 3600));
        }
    });
    let (conn, screen) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen].root;
    conn.randr_select_input(root, NotifyMask::SCREEN_CHANGE)?;
    conn.flush()?;
    loop {
        conn.wait_for_event()?;
        // Dragging a window edge sends a burst: wait for it to settle.
        loop {
            std::thread::sleep(Duration::from_millis(250));
            let mut more = false;
            while conn.poll_for_event()?.is_some() {
                more = true;
            }
            if !more {
                break;
            }
        }
        paint();
    }
}
