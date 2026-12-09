use super::*;

#[test]
fn two_attachments_with_the_same_name_are_both_filed_by_hand() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    let mail = add_mail(
        &setup,
        &mut server,
        1,
        "Hello",
        &[("image001.png", "first"), ("image001.png", "second")],
    );

    let placed = crate::sorting::file_mail_once(
        &setup.access,
        &server,
        (ACCOUNT, "INBOX", mail),
        (&id("t1"), std::path::Path::new("")),
        None,
        "by hand".to_owned(),
    )
    .unwrap();

    assert_eq!(placed.len(), 2, "{placed:?}");
    assert_eq!(
        fs::read_to_string(setup.path("T1/image001.png")).unwrap(),
        "first"
    );
    assert_eq!(
        fs::read_to_string(setup.path("T1/image001 (2).png")).unwrap(),
        "second"
    );
}

#[test]
fn an_attachment_whose_name_the_target_holds_already_is_filed_beside_it() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    let mail = add_mail(&setup, &mut server, 1, "Hello", &[("note.txt", "new")]);
    setup.write("T1/note.txt", "old");

    let placed = crate::sorting::file_mail_once(
        &setup.access,
        &server,
        (ACCOUNT, "INBOX", mail),
        (&id("t1"), std::path::Path::new("")),
        None,
        "by hand".to_owned(),
    )
    .unwrap();

    assert_eq!(placed, [setup.path("T1/note (2).txt")]);
    assert_eq!(
        fs::read_to_string(setup.path("T1/note.txt")).unwrap(),
        "old"
    );
}

#[test]
fn a_direction_character_in_an_attachment_name_does_not_reach_the_disk() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    let mail = add_mail(
        &setup,
        &mut server,
        1,
        "Hello",
        &[("invoice\u{202E}fdp.exe", "x")],
    );

    let placed = crate::sorting::file_mail_once(
        &setup.access,
        &server,
        (ACCOUNT, "INBOX", mail),
        (&id("t1"), std::path::Path::new("")),
        None,
        "by hand".to_owned(),
    )
    .unwrap();

    assert_eq!(placed, [setup.path("T1/invoicefdp.exe")]);
}
