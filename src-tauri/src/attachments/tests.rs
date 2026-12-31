use super::*;

const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 13, 10, 26, 10, 0, 0];

#[test]
fn fr_ctx_09_tc_ctx_009_text_in_utf8_and_utf16_and_images_are_known() {
    let thai = "สวัสดี\n";
    let utf16: Vec<u8> = [0xff, 0xfe]
        .into_iter()
        .chain(thai.encode_utf16().flat_map(u16::to_le_bytes))
        .collect();

    assert_eq!(
        content_of(thai.as_bytes()),
        Some(Content::Text(thai.into()))
    );
    assert_eq!(content_of(&utf16), Some(Content::Text(thai.into())));
    assert_eq!(content_of(PNG), Some(Content::Image("image/png")));
    assert_eq!(content_of(b"GIF89a.."), Some(Content::Image("image/gif")));
}

#[test]
fn fr_ctx_09_a_pdf_a_word_file_and_other_binary_are_not_text() {
    assert_eq!(content_of(b"%PDF-1.7\nhello"), None);
    assert_eq!(content_of(b"PK\x03\x04\x00\x00"), None);
    assert_eq!(content_of(&[0xc3, 0x28]), None);
}

#[test]
fn fr_ctx_09_the_token_estimate_is_that_of_the_web_view() {
    assert_eq!(tokens_in("abcdefgh"), 2);
    assert_eq!(tokens_in("กขค"), 2);
    assert_eq!(tokens_in("abcde กขค"), 4);
}

#[test]
fn fr_ctx_09_chunks_put_together_are_the_text() {
    let text = "บรรทัด\n".repeat(1000) + &"ก".repeat(4000);

    let pieces = chunks(&text);

    assert!(pieces.len() > 3);
    assert_eq!(pieces.concat(), text);
}

fn document(middle: &str) -> String {
    let filler = "รายการทั่วไปของเอกสารฉบับนี้ ไม่มีอะไรพิเศษ\n".repeat(400);
    format!("หัวเอกสาร\n{filler}{middle}\n{filler}ท้ายเอกสาร\n")
}

#[test]
fn fr_ctx_09_tc_ctx_010_a_thai_word_found_only_in_the_middle_is_sent() {
    let text = document("ค่าปรับล่าช้าคือ 750 บาทต่อวัน");

    let part = excerpt(&text, "ค่าปรับเท่าไร", 2000);

    assert!(part.contains("750 บาทต่อวัน"), "{part}");
    assert!(tokens_in(&part) <= 2000 && tokens_in(&part) < tokens_in(&text) / 5);
}

#[test]
fn fr_ctx_09_a_question_matching_nothing_gets_the_start_and_something_always_goes() {
    let text = document("x");

    assert!(excerpt(&text, "zzz", 2000).starts_with("หัวเอกสาร"));
    assert!(!excerpt(&text, "เอกสาร", 1).is_empty());
}
