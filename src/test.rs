#[cfg(test)]
mod test {
    use super::*;

    #[aidoku_test]
    fn test_xor_decrypt_raw_mode() {
        let data = vec![0x48, 0x65, 0x6c, 0x6c, 0x6f]; // "Hello"
        let decrypted = xor_decrypt(&data, "0000000000000000"); // key of all zeros
        assert_eq!(decrypted, data);
    }

    #[aidoku_test]
    fn test_xor_decrypt_with_key() {
        let data = vec![0x41, 0x42, 0x43]; // "ABC"
        // XOR with key byte 0x01 → "@AB"
        let decrypted = xor_decrypt(&data, "0102030405060708090a0b0c0d0e0f10");
        assert_eq!(decrypted, vec![0x40, 0x40, 0x40]); // 0x41^0x01=0x40, 0x42^0x02=0x40, 0x43^0x03=0x40
    }

    #[aidoku_test]
    fn test_percent_encode() {
        assert_eq!(percent_encode("hello"), "hello");
        assert_eq!(percent_encode("hello world"), "hello%20world");
        assert_eq!(percent_encode("テスト"), "%E3%83%86%E3%82%B9%E3%83%88");
    }

    #[aidoku_test]
    fn test_parse_date() {
        assert_eq!(parse_date("2024-01-15"), Some(1705276800));
        assert_eq!(parse_date("2024-01-15T10:30:00Z"), Some(1705276800));
        assert_eq!(parse_date("invalid"), None);
        assert_eq!(parse_date("2024-1"), None);
    }

    #[aidoku_test]
    fn test_series_result_to_manga() {
        let result = SeriesResult {
            code: String::from("KC_TEST_S"),
            original_thumbnail: None,
            book_cover: Some(String::from("https://example.com/cover.jpg")),
            title: String::from("Test Manga"),
            is_original: Some(true),
            language: Some(String::from("ja")),
            serialization_status: Some(String::from("ongoing")),
            catch_copy: None,
            authors: None,
            internal: Some(InternalInfo {
                label_names: Some(vec![String::from("FLOS COMIC"), String::from("for girls")]),
            }),
            label_info: None,
            latest_update_date: None,
            episode: None,
            is_new: None,
        };
        let manga = result.to_manga("/detail/KC_TEST_S");
        assert_eq!(manga.key, "/detail/KC_TEST_S");
        assert_eq!(manga.title, "Test Manga");
        assert_eq!(
            manga.cover,
            Some(String::from("https://example.com/cover.jpg"))
        );
        assert!(matches!(manga.status, MangaStatus::Ongoing));
        assert_eq!(manga.viewer, Viewer::RightToLeft);
    }

    #[aidoku_test]
    fn test_episode_to_chapter_locked() {
        let episode = Episode {
            id: String::from("ep1"),
            code: String::from("KC_TEST_E1"),
            title: String::from("第1話"),
            sub_title: None,
            update_date: Some(String::from("2024-01-15T02:00:00Z")),
            internal: Internal { episode_no: 1 },
            is_active: false,
        };
        let chapter = episode.to_chapter("/detail/KC_TEST_S");
        assert!(chapter.locked);
        assert_eq!(chapter.title, Some(String::from("🔒 第1話")));
        assert_eq!(chapter.chapter_number, Some(1.0));
        assert_eq!(chapter.language, Some(String::from("ja")));
    }

    #[aidoku_test]
    fn test_episode_to_chapter_unlocked_with_subtitle() {
        let episode = Episode {
            id: String::from("ep2"),
            code: String::from("KC_TEST_E2"),
            title: String::from("第1話"),
            sub_title: Some(String::from("プロローグ")),
            update_date: None,
            internal: Internal { episode_no: 2 },
            is_active: true,
        };
        let chapter = episode.to_chapter("/detail/KC_TEST_S");
        assert!(!chapter.locked);
        assert_eq!(chapter.title, Some(String::from("第1話 - プロローグ")));
        assert_eq!(chapter.chapter_number, Some(2.0));
    }
}
