use import_types::SourceFile;

#[test]
fn a_file_only_reaches_the_folder_of_the_assets() {
    let disk = tempfile::tempdir().unwrap();
    let assets = disk.path().join("assets");
    std::fs::create_dir_all(assets.join("models")).unwrap();
    std::fs::write(disk.path().join("secret"), "no").unwrap();
    std::fs::write(assets.join("models/car.gltf"), "car").unwrap();
    std::fs::write(assets.join("paint.png"), "paint").unwrap();

    let file = SourceFile::new(&assets, "models/car.gltf");
    assert_eq!(file.read().unwrap(), b"car");
    assert_eq!(file.read_neighbor("../paint.png").unwrap(), b"paint");
    for path in ["../../secret", "/etc/hostname", "nothing.png"] {
        assert!(file.read_neighbor(path).is_err(), "{path}");
    }
}
