#![cfg(target_os = "linux")]

use zbus::{
    message::{Flags, Header},
    zvariant::{serialized::Context, to_bytes, Endian, Value},
};

#[test]
fn dbus_extensions_preserve_known_fields_and_flags() {
    for (endian, marker) in [(Endian::Little, b'l'), (Endian::Big, b'B')] {
        for (code, flags) in [(Some(42u8), 1u8), (None, 0x81), (Some(255), 0x81)] {
            let mut fields = vec![(3u8, Value::from("Ping"))];
            if let Some(code) = code {
                fields.insert(0, (code, Value::from(123u32)));
            }
            // D-Bus method call with a forward-compatible header extension.
            let wire = (marker, 1u8, flags, 1u8, 0u32, 1u32, fields);
            let bytes = to_bytes(Context::new_dbus(endian, 0), &wire).unwrap();
            let (header, _) = bytes.deserialize::<Header<'_>>().unwrap();
            assert_eq!(header.member().unwrap(), "Ping");
            assert_eq!(
                header.primary().flags().bits(),
                Flags::NoReplyExpected as u8
            );
        }
    }
}
