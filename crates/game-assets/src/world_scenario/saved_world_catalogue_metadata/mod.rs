use quick_xml::{events::Event, Reader};
use std::{io, path::Path};

pub fn read_saved_world_display_name(bytes: &[u8]) -> io::Result<String> {
    let (_, text) =
        z2f::text::decoding::decode_blue_fang_source_text_from_utf8_or_utf16_bytes(bytes)?;
    let text =
        z2f::text::xml_like_document_syntax::repair_observed_blue_fang_xml_like_document_syntax(
            Path::new("saved/world.zt2"),
            &text,
        );
    let mut reader = Reader::from_str(&text);
    let mut depth = 0_usize;
    let mut context_child_depth = None;
    loop {
        match reader.read_event().map_err(io::Error::other)? {
            Event::Start(node) | Event::Empty(node)
                if context_child_depth == Some(depth) && node.local_name().as_ref() == b"ZTStatus" =>
            {
                let name = node
                    .try_get_attribute(b"zooName")
                    .map_err(io::Error::other)?
                    .ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidData, "saved zoo has no display name")
                    })?;
                let name = name
                    .decode_and_unescape_value(reader.decoder())
                    .map_err(io::Error::other)?
                    .into_owned();
                if name.is_empty() || name.chars().any(char::is_control) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "saved zoo display name is empty or contains control characters",
                    ));
                }
                return Ok(name);
            }
            Event::Start(node) => {
                if depth == 0 {
                    context_child_depth = match node.local_name().as_ref() {
                        b"BFContext" => Some(1),
                        b"saveRoot" => None,
                        _ => return Err(io::Error::new(
                            io::ErrorKind::InvalidData, "saved zoo has no save context",
                        )),
                    };
                } else if depth == 1 && context_child_depth.is_none() {
                    if node.local_name().as_ref() != b"BFContext" {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData, "saved zoo has no save context",
                        ));
                    }
                    context_child_depth = Some(2);
                }
                depth = depth.checked_add(1).ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, "saved zoo nesting overflow")
                })?;
            }
            Event::End(_) => {
                depth = depth.checked_sub(1).ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, "saved zoo nesting underflow")
                })?;
                if context_child_depth.is_some_and(|child_depth| depth + 1 == child_depth) {
                    context_child_depth = None;
                }
            }
            Event::Eof => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "saved zoo has no status record",
                ))
            }
            _ => {}
        }
    }
}


#[cfg(test)]
mod saved_context_catalogue_tests {
    use super::*;

    #[test]
    fn wrapped_and_direct_contexts_have_identical_display_names() {
        let context = r#"<BFContext><ZTStatus zooName="Zoo &amp; Park"/></BFContext>"#;
        for xml in [context.to_owned(), format!("<saveRoot>{context}</saveRoot>")] {
            assert_eq!(read_saved_world_display_name(xml.as_bytes()).unwrap(), "Zoo & Park");
        }
        let xml = "<BFContext><ZTStatus zooName=\"動物園\"/></BFContext>";
        let mut utf16 = vec![0xff, 0xfe];
        for word in xml.encode_utf16() {
            utf16.extend_from_slice(&word.to_le_bytes());
        }
        assert_eq!(read_saved_world_display_name(&utf16).unwrap(), "動物園");
    }

    #[test]
    fn unrelated_and_nested_status_records_do_not_supply_a_name() {
        for xml in [
            r#"<other><ZTStatus zooName="wrong"/></other>"#,
            r#"<BFContext><Other><ZTStatus zooName="wrong"/></Other></BFContext>"#,
            r#"<saveRoot><Other><ZTStatus zooName="wrong"/></Other></saveRoot>"#,
            r#"<saveRoot><BFContext/><Other><ZTStatus zooName="wrong"/></Other></saveRoot>"#,
        ] {
            assert!(read_saved_world_display_name(xml.as_bytes()).is_err(), "{xml}");
        }
    }
}
