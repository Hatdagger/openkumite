//! Keep a game family from acquiring a device or embedding an engine crate again.
use std::path::Path;

#[test]
fn game_rules_and_engine_services_are_independent() {
    let game = include_str!("../Cargo.toml");
    for name in ["kumite_net", "kumite_audio", "kumite_render", "wgpu", "winit", "rodio", "cpal", "matchbox_socket", "gilrs", "ggrs"] {
        assert!(!game.lines().any(|line| line.trim_start().split(['.', ' ', '=']).next() == Some(name)), "game rules depend on {name}");
    }
    for service in [
        include_str!("../../kumite_assets/Cargo.toml"),
        include_str!("../../kumite_render/Cargo.toml"),
        include_str!("../../kumite_audio/Cargo.toml"),
        include_str!("../../kumite_net/Cargo.toml"),
        include_str!("../../kumite_fs/Cargo.toml"),
    ] {
        assert!(!service.contains("kumite_game"), "service must accept game data via its public API");
    }
}

#[test]
fn families_use_engine_backends() -> std::io::Result<()> {
    fn visit(dir: &Path) -> std::io::Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let path = entry?.path();
            if path.is_dir() {
                visit(&path)?;
                continue;
            }
            assert_ne!(path.file_name().and_then(|f| f.to_str()), Some("Cargo.toml"), "nested engine at {}", path.display());
            if !path.extension().is_some_and(|ext| ext == "rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path)?;
            for backend in ["wgpu::", "rodio::", "cpal::", "matchbox_socket::", "gilrs::", "ggrs::", "UdpSocket::bind", "TcpStream::connect"] {
                assert!(!text.contains(backend), "{} uses {backend} directly", path.display());
            }
        }
        Ok(())
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    visit(&root.join("src"))?;
    visit(&root.join("../../app/src/games"))
}
