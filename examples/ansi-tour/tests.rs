use super::*;
use vtium_art::Picture;

#[test]
fn both_originals_are_complete_ice_pictures_with_half_blocks() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("art");
    write_demo(&dir).unwrap();
    for (name, width) in [("01-beacon.ans", 80), ("02-skyline.ans", 144)] {
        let data = fs::read(dir.join(name)).unwrap();
        let picture = Picture::parse(&data, 1, false).unwrap();
        assert_eq!((picture.width(), picture.height()), (width, 24));
        assert_eq!(picture.dropped(), 0);
        assert!(!picture.truncated());
        let sauce = picture.sauce.as_ref().unwrap();
        let (body, record) = data.split_at(data.len() - 128);
        assert_eq!(body.last(), Some(&0x1a));
        assert_eq!(&record[90..94], &(body.len() as u32 - 1).to_le_bytes());
        assert_eq!(sauce.flags & 1, 1);
        assert_eq!(sauce.font_set(), Some("ansi-ibm-vga-8x16"));
        let mut output = Vec::new();
        for y in 0..24 {
            picture.row(&mut output, y, 0, width).unwrap();
        }
        let text = String::from_utf8(output).unwrap();
        assert_eq!(text.matches('▀').count(), width * 24);
        assert!(!text.contains("\x1b[0;5;"));
        assert!(text.contains("48;2;255;255;85m"));
    }
}

#[test]
fn existing_directory_is_left_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("01-beacon.ans");
    fs::write(&path, b"keep").unwrap();
    assert_eq!(
        write_demo(tmp.path()).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(path).unwrap(), b"keep");
}

#[test]
fn partial_mirror_plays_only_the_picks_in_order() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let first = root.join(PICKS[0]);
    let last = root.join(PICKS[3]);
    for path in [&last, &first] {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"test").unwrap();
    }
    fs::write(root.join("unrelated.ans"), b"skip").unwrap();
    assert_eq!(select(&root).unwrap(), [first, last]);
}

#[test]
fn an_empty_mirror_does_not_launch_the_viewer() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(select(tmp.path()).is_err());
}

#[test]
fn a_link_cannot_select_a_file_outside_the_mirror() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("mirror");
    let path = root.join(PICKS[0]);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let outside = tmp.path().join("other.ans");
    fs::write(&outside, b"skip").unwrap();
    std::os::unix::fs::symlink(outside, path).unwrap();
    assert!(select(&root).is_err());
}
