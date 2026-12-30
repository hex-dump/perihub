//! The texts of the errors that the interface reads. The window tells many of them apart by their words (see
//! `KNOWN_ERRORS` in app/src/lib/api.ts, and the test of `commands.rs` that reads that table): a text changed here
//! would send an error to another message there, or to none, without anything failing. A new error that is added
//! belongs here too, with the key of api.ts it is meant to reach (or none, to be shown as it is).

use perihub_core::Error;
use perihub_core::error::HidppErrorCode;

#[test]
fn the_texts_of_the_errors_the_interface_tells_apart_are_these() {
    let texts: Vec<(Error, &str)> = vec![
        (Error::ReadOnly, "Read-only mode is on"),
        (Error::Unreachable, "the mouse is turned off or asleep"),
        (Error::Timeout, "the device did not respond in time"),
        (Error::NotConnected, "device not connected"),
        (Error::OtherDevice, "a different device answers in this receiver slot"),
        (Error::Hidpp(HidppErrorCode(0x08)), "the device rejected the command: device busy (0x08)"),
        (Error::InUse, "another program is using the device (Logitech's software?), so it does not answer PeriHub"),
        (Error::Hidpp(HidppErrorCode(0x02)), "the device rejected the command: invalid argument (0x02)"),
        (Error::Hidpp(HidppErrorCode(0x09)), "the device rejected the command: unsupported (0x09)"),
        (Error::Hidpp(HidppErrorCode(0x7F)), "the device rejected the command: undocumented code (0x7f)"),
        (Error::FeatureMissing(0x8100), "feature 0x8100 is not available on this device"),
        (Error::Protocol("a short answer".into()), "unexpected response from the device: a short answer"),
        (Error::Invalid("profile 7".into()), "invalid value: profile 7"),
        (
            Error::Hid(hidapi::HidError::HidApiError { message: "no such device".into() }),
            "HID error: hidapi error: no such device",
        ),
    ];
    for (error, text) in &texts {
        assert_eq!(&error.to_string(), text, "{error:?}");
    }
}

/// A write that Windows leaves pending is found by the text hidapi gives it (issues #40 and #156): another message from
/// hidapi is not one.
#[test]
fn a_stalled_write_is_told_by_the_text_hidapi_gives_it() {
    let hid = |message: &str| Error::Hid(hidapi::HidError::HidApiError { message: message.into() });
    assert!(hid("hid_write/WaitForSingleObject: The wait operation timed out.").is_write_stall());
    assert!(!hid("WriteFile: (0x00000005) Access is denied.").is_write_stall());
    assert!(!Error::Timeout.is_write_stall());
}
