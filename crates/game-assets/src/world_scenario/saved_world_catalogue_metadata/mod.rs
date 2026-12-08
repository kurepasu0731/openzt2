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
    let invalid = |message| io::Error::new(io::ErrorKind::InvalidData, message);
    let mut depth = 0_usize;
    let mut root_seen = false;
    let mut wrapped = false;
    let mut context_seen = false;
    let mut context_child_depth = None;
    let mut display_name = None;
    loop {
        let event = reader.read_event().map_err(io::Error::other)?;
        match &event {
            Event::Start(node) | Event::Empty(node) => {
                let local = node.local_name();
                let tag = local.as_ref();
                let opens = matches!(&event, Event::Start(_));
                if depth == 0 {
                    if root_seen {
                        return Err(invalid("saved zoo has multiple root records"));
                    }
                    root_seen = true;
                    match tag {
                        b"BFContext" => {
                            context_seen = true;
                            if opens {
                                context_child_depth = Some(1);
                            }
                        }
                        b"saveRoot" => wrapped = true,
                        _ => return Err(invalid("saved zoo has no save context")),
                    }
                } else if wrapped && depth == 1 && tag == b"BFContext" {
                    if context_seen {
                        return Err(invalid("saved zoo has multiple save contexts"));
                    }
                    context_seen = true;
                    if opens {
                        context_child_depth = Some(2);
                    }
                } else if context_child_depth == Some(depth) && tag == b"ZTStatus" {
                    if display_name.is_some() {
                        return Err(invalid("saved zoo has multiple status records"));
                    }
                    let name = node
                        .try_get_attribute(b"zooName")
                        .map_err(io::Error::other)?
                        .ok_or_else(|| invalid("saved zoo has no display name"))?
                        .decode_and_unescape_value(reader.decoder())
                        .map_err(io::Error::other)?
                        .into_owned();
                    if name.trim().is_empty() || name.chars().any(char::is_control) {
                        return Err(invalid("saved zoo display name is empty or contains control characters"));
                    }
                    display_name = Some(name);
                }
                if opens {
                    depth = depth.checked_add(1)
                        .ok_or_else(|| invalid("saved zoo nesting overflow"))?;
                }
            }
            Event::End(_) => {
                if context_child_depth == Some(depth) {
                    context_child_depth = None;
                }
                depth = depth.checked_sub(1)
                    .ok_or_else(|| invalid("saved zoo nesting underflow"))?;
            }
            Event::Text(text) if depth == 0 && text.as_ref().iter().any(|byte| !byte.is_ascii_whitespace()) => {
                return Err(invalid("saved zoo contains text outside its root record"));
            }
            Event::CData(_) if depth == 0 => {
                return Err(invalid("saved zoo contains CDATA outside its root record"));
            }
            Event::Eof => {
                if depth != 0 {
                    return Err(invalid("saved zoo contains unclosed records"));
                }
                if !context_seen {
                    return Err(invalid("saved zoo has no save context"));
                }
                return display_name.ok_or_else(|| invalid("saved zoo has no status record"));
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

    #[test]
    fn catalogue_rejects_duplicate_and_truncated_save_records() {
        for xml in [
            r#"<saveRoot><BFContext><ZTStatus zooName="first"/></BFContext><BFContext/></saveRoot>"#,
            r#"<BFContext><ZTStatus zooName="first"/><ZTStatus zooName="second"/></BFContext>"#,
            r#"<BFContext><ZTStatus zooName="first"/><Unclosed>"#,
            r#"<BFContext><ZTStatus zooName="first"/></BFContext><BFContext><ZTStatus zooName="second"/></BFContext>"#,
            r#"<BFContext><ZTStatus zooName="first"/></BFContext>trailing corruption"#,
            r#"<BFContext><ZTStatus zooName="first"/></BFContext><unfinished"#,
            r#"<BFContext><ZTStatus zooName="first"/></BFContext><![CDATA[trailing]]>"#,
            r#"<BFContext><ZTStatus zooName="   "/></BFContext>"#,
            r#"<saveRoot><BFContext/><Unrelated><ZTStatus zooName="wrong"/></Unrelated></saveRoot>"#,
        ] {
            assert!(read_saved_world_display_name(xml.as_bytes()).is_err(), "{xml}");
        }
    }

    #[test]
    fn catalogue_preserves_name_of_valid_context_with_nested_status() {
        let xml = r#"<saveRoot><BFContext><Other><ZTStatus zooName="wrong"/></Other><ZTStatus zooName="正しい動物園"/><Other/></BFContext></saveRoot>"#;
        assert_eq!(read_saved_world_display_name(xml.as_bytes()).unwrap(), "正しい動物園");
    }
}
