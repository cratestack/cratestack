use super::*;

#[test]
fn bare_and_resumable_read_and_the_rest_is_refused() {
    assert_eq!(
        parse_stream_attribute("@stream"),
        Ok(StreamOptions { resumable: false })
    );
    assert_eq!(
        parse_stream_attribute("@stream(resumable)"),
        Ok(StreamOptions { resumable: true })
    );
    assert_eq!(
        parse_stream_attribute("@stream( resumable )"),
        Ok(StreamOptions { resumable: true })
    );
    assert!(
        parse_stream_attribute("@stream(checkpoint: 16)")
            .unwrap_err()
            .contains("not supported yet")
    );
    assert!(
        parse_stream_attribute("@stream(x)")
            .unwrap_err()
            .contains("not a stream option")
    );
    assert!(parse_stream_attribute("@stream(").is_err());
    assert!(parse_stream_attribute("@streams").is_err());
}

#[test]
fn the_resume_header_name_is_fixed() {
    assert_eq!(RESUME_HEADER, "Cratestack-Resume");
}
