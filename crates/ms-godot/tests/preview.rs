//! Drives real Godot on every renderer. Windows stay hidden, but each test starts a process.
use ms_engine::Image8;
use ms_godot::*;
use ms_graph::Channel;
use std::time::{Duration, Instant};

fn solid(channel: Channel, rgb: [u8; 3]) -> Map {
    let (w, h) = (16u32, 16u32);
    let mut rgba = Vec::new();
    for _ in 0..w * h {
        rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    }
    Map { channel, image: Image8 { width: w, height: h, rgba } }
}

/// Waits for a frame matching `pred`, keeping Godot's log to help explain a failure.
fn wait_frame(p: &Preview, what: &str, pred: impl Fn(&Frame) -> bool) -> Frame {
    let deadline = Instant::now() + Duration::from_secs(45);
    let mut log = Vec::new();
    let mut last = None;
    while Instant::now() < deadline {
        match p.events().recv_timeout(Duration::from_millis(250)) {
            Ok(PreviewEvent::Frame(f)) if pred(&f) => return f,
            Ok(PreviewEvent::Frame(f)) => last = Some((f.seq, f.generation, f.width, f.height)),
            Err(_) => {}
            Ok(PreviewEvent::Log(l)) => log.push(l),
            Ok(PreviewEvent::Exited(r)) => panic!("{what}: Godot exited: {r}\n{}", log.join("\n")),
        }
    }
    panic!("{what}: timed out; last other frame (seq, generation, w, h): {last:?}\n{}", log.join("\n"));
}

fn center(f: &Frame) -> [u8; 3] {
    let i = ((f.height / 2 * f.width + f.width / 2) * 4) as usize;
    [f.rgba[i], f.rgba[i + 1], f.rgba[i + 2]]
}

fn exercise(renderer: Renderer) {
    let godot = find_godot(None).expect("this test needs Godot 4");
    let mut p = Preview::start(&godot, renderer).unwrap();
    // The real renderer, not a silent fallback.
    assert_eq!(p.info().method, renderer.method(), "{:?}", p.info());
    p.set_mesh("sphere").unwrap();
    p.set_environment("neutral").unwrap();

    let g = p.set_material(&[solid(Channel::BaseColor, [230, 20, 20])], false).unwrap();
    let f = wait_frame(&p, "red", |f| f.generation == g);
    assert_eq!(f.rgba.len() as u32, f.width * f.height * 4);
    let red = center(&f);
    // The first frame of a generation must already show it.
    assert!(red[0] > red[1].saturating_add(40) && red[0] > red[2].saturating_add(40), "{renderer:?}: expected red, got {red:?}");

    let g = p.set_material(&[solid(Channel::BaseColor, [20, 20, 230])], false).unwrap();
    let f = wait_frame(&p, "blue", |f| f.generation == g);
    let blue = center(&f);
    assert!(blue[2] > blue[1].saturating_add(40) && blue[2] > blue[0].saturating_add(40), "{renderer:?}: expected blue, got {blue:?}");

    p.resize(200, 100).unwrap();
    wait_frame(&p, "resize", |f| f.width == 200 && f.height == 100);

    // Removing a channel must remove its effect, not leave the old texture bound.
    let g = p.set_material(&[], false).unwrap();
    let f = wait_frame(&p, "default", |f| f.generation == g && f.width == 200);
    let c = center(&f);
    assert!((c[0] as i32 - c[2] as i32).abs() < 25, "{renderer:?}: material not cleared: {c:?}");

    // A full PBR set must load on every renderer.
    let g = p.set_material(&[
        solid(Channel::BaseColor, [200, 180, 150]),
        solid(Channel::Normal, [128, 128, 255]),
        solid(Channel::Roughness, [128, 128, 128]),
        solid(Channel::Metallic, [0, 0, 0]),
        solid(Channel::AmbientOcclusion, [255, 255, 255]),
        solid(Channel::Height, [128, 128, 128]),
        solid(Channel::Emission, [0, 0, 0]),
        solid(Channel::Subsurface, [0, 0, 0]),
    ], false).unwrap();
    wait_frame(&p, "full pbr", |f| f.generation == g);

    let mut errors = Vec::new();
    while let Ok(ev) = p.events().try_recv() {
        if let PreviewEvent::Log(l) = ev {
            if l.contains("ERROR") { errors.push(l); }
        }
    }
    assert!(errors.is_empty(), "{renderer:?} logged errors: {errors:#?}");
}

#[test]
fn forward_plus_renders_materials() { exercise(Renderer::ForwardPlus) }
#[test]
fn mobile_renders_materials() { exercise(Renderer::Mobile) }
#[test]
fn compatibility_renders_materials() { exercise(Renderer::Compatibility) }

#[test]
fn camera_and_mesh_change_the_image() {
    let godot = find_godot(None).unwrap();
    let mut p = Preview::start(&godot, Renderer::Compatibility).unwrap();
    let m = [solid(Channel::BaseColor, [200, 200, 200])];
    let g = p.set_material(&m, false).unwrap();
    let a = wait_frame(&p, "first", |f| f.generation == g);
    // Godot handles commands in order, so a frame with the following material's generation was
    // drawn after the change. Counting frames would not show that: some may already be queued.
    p.set_mesh("cube").unwrap();
    let g = p.set_material(&m, false).unwrap();
    let b = wait_frame(&p, "cube", |f| f.generation == g);
    assert_ne!(a.rgba, b.rgba, "changing the mesh changed nothing");
    p.set_camera(2.0, -0.2, 5.0).unwrap();
    let g = p.set_material(&m, false).unwrap();
    let c = wait_frame(&p, "camera", |f| f.generation == g);
    assert_ne!(b.rgba, c.rgba, "moving the camera changed nothing");
}

#[test]
fn stops_rendering_when_idle() {
    let godot = find_godot(None).unwrap();
    let p = Preview::start(&godot, Renderer::Compatibility).unwrap();
    wait_frame(&p, "initial", |_| true);
    // A preview that keeps rendering never goes quiet. Waiting for a gap rather than a fixed time
    // keeps this reliable on a loaded machine.
    let quiet = Duration::from_millis(1000);
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut last_frame = Instant::now();
    while last_frame.elapsed() < quiet {
        assert!(Instant::now() < deadline, "Godot keeps rendering while nothing changes");
        if let Ok(PreviewEvent::Frame(_)) = p.events().recv_timeout(Duration::from_millis(50)) {
            last_frame = Instant::now();
        }
    }
}

#[test]
fn dropping_preview_ends_the_process_and_cleans_up() {
    let godot = find_godot(None).unwrap();
    let mut p = Preview::start(&godot, Renderer::Compatibility).unwrap();
    assert!(p.is_running());
    let g = p.set_material(&[solid(Channel::BaseColor, [1, 2, 3])], false).unwrap();
    wait_frame(&p, "frame", |f| f.generation == g);
    let dir = p.texture_dir().to_path_buf();
    assert!(dir.is_dir());
    let start = Instant::now();
    drop(p);
    assert!(start.elapsed() < Duration::from_secs(4), "shutdown too slow");
    assert!(!dir.exists(), "texture folder left behind");
}

#[test]
fn bad_executable_reports_an_error() {
    let e = find_godot(Some(std::path::Path::new("/nonexistent/godot")));
    assert!(matches!(e, Err(GodotError::BadExecutable(..))));
}

/// A texture and a plain property holding the same sRGB color must render identically. If
/// raw texture data were converted to or from sRGB twice, the preview would misrepresent every
/// material, and no test that only checks "is it red" would notice.
fn check_color_accuracy(renderer: Renderer) {
    let godot = find_godot(None).unwrap();
    let mut p = Preview::start(&godot, renderer).unwrap();
    p.set_environment("neutral").unwrap();
    p.set_mesh("sphere").unwrap();
    for rgb in [[180u8, 90, 60], [60, 140, 200], [128, 128, 128]] {
        let g = p.set_material(&[solid(Channel::BaseColor, rgb)], false).unwrap();
        let tex = center(&settled(&p, g));
        let c: Vec<f32> = rgb.iter().map(|v| *v as f32 / 255.0).collect();
        let g = p.set_material_values(serde_json::json!({"albedo_color": [c[0], c[1], c[2], 1.0]})).unwrap();
        let val = center(&settled(&p, g));
        for i in 0..3 {
            assert!(
                (tex[i] as i32 - val[i] as i32).abs() <= 3,
                "{renderer:?} {rgb:?}: texture renders {tex:?} but the same color as a value renders {val:?}"
            );
        }
    }
}

/// The last frame for a generation, after lighting has settled.
fn settled(p: &Preview, generation: u32) -> Frame {
    let mut f = wait_frame(p, "material", |f| f.generation == generation);
    let quiet = Instant::now() + Duration::from_millis(700);
    while Instant::now() < quiet {
        if let Ok(PreviewEvent::Frame(n)) = p.events().recv_timeout(Duration::from_millis(100)) {
            if n.generation == generation { f = n; }
        }
    }
    f
}

#[test]
fn texture_color_is_accurate_forward_plus() { check_color_accuracy(Renderer::ForwardPlus) }
#[test]
fn texture_color_is_accurate_mobile() { check_color_accuracy(Renderer::Mobile) }
#[test]
fn texture_color_is_accurate_compatibility() { check_color_accuracy(Renderer::Compatibility) }

fn luminance(c: [u8; 3]) -> f32 {
    0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32
}

/// Asks Godot itself which way +Y points in a normal map, rather than trusting our formula:
/// lit from above, a surface whose normal map leans toward +Y must be the brighter one.
fn check_normal_direction(renderer: Renderer) {
    let godot = find_godot(None).unwrap();
    let mut p = Preview::start(&godot, renderer).unwrap();
    p.set_environment("studio").unwrap();
    p.set_mesh("plane").unwrap();
    p.set_camera(0.0, 0.0, 2.0).unwrap();
    let mut render = |n: [u8; 3]| {
        let g = p.set_material(&[
            solid(Channel::BaseColor, [150, 150, 150]),
            solid(Channel::Normal, n),
            solid(Channel::Roughness, [255, 255, 255]),
        ], false).unwrap();
        luminance(center(&settled(&p, g)))
    };
    let (up, down) = (render([128, 218, 218]), render([128, 38, 218]));
    assert!(up > down + 5.0, "{renderer:?}: +Y normal {up} should be brighter than -Y normal {down} when lit from above");
}

#[test]
fn normal_y_points_up_forward_plus() { check_normal_direction(Renderer::ForwardPlus) }
#[test]
fn normal_y_points_up_mobile() { check_normal_direction(Renderer::Mobile) }
#[test]
fn normal_y_points_up_compatibility() { check_normal_direction(Renderer::Compatibility) }

/// The last frame until Godot goes idle.
fn idle_frame(p: &Preview) -> Frame {
    let mut f = wait_frame(p, "any frame", |_| true);
    while let Ok(ev) = p.events().recv_timeout(Duration::from_millis(1000)) {
        if let PreviewEvent::Frame(n) = ev { f = n; }
    }
    f
}

/// Godot stops rendering when idle, so a change of lighting must be complete by then. The image
/// holds still for many frames before a late update, so "stopped changing" would not prove this.
/// The environment changes straight after starting, as when the app restores its state: that is
/// when the sky is still being processed.
fn check_lighting_settles(renderer: Renderer) {
    let godot = find_godot(None).unwrap();
    let mut p = Preview::start(&godot, renderer).unwrap();
    let m = [solid(Channel::BaseColor, [180, 90, 60])];
    p.set_environment("neutral").unwrap();
    p.set_material(&m, false).unwrap();
    for env in ["neutral", "sunset"] {
        p.set_environment(env).unwrap();
        let idle = center(&idle_frame(&p));
        for _ in 0..8 {
            p.set_material(&m, false).unwrap();
            std::thread::sleep(Duration::from_millis(60));
        }
        let later = center(&idle_frame(&p));
        assert_eq!(idle, later, "{renderer:?} {env}: showed stale lighting until something else redrew");
    }
}

#[test]
fn lighting_settles_forward_plus() { check_lighting_settles(Renderer::ForwardPlus) }
#[test]
fn lighting_settles_mobile() { check_lighting_settles(Renderer::Mobile) }
#[test]
fn lighting_settles_compatibility() { check_lighting_settles(Renderer::Compatibility) }

/// Summed RGB over the frame, for comparing how much light two renders carry.
fn light_sum(f: &Frame) -> [u64; 3] {
    let mut s = [0u64; 3];
    for p in f.rgba.chunks_exact(4) {
        for c in 0..3 {
            s[c] += p[c] as u64;
        }
    }
    s
}

/// Subsurface light shows on a backlit mesh, tinted by the map, and only where it is connected.
#[test]
fn subsurface_glows_through_a_backlit_mesh() {
    let godot = find_godot(None).unwrap();
    let mut p = Preview::start(&godot, Renderer::ForwardPlus).unwrap();
    p.set_mesh("sphere").unwrap();
    p.set_environment("backlit").unwrap();
    let base = solid(Channel::BaseColor, [200, 200, 200]);
    let g = p.set_material(std::slice::from_ref(&base), false).unwrap();
    let plain = idle_frame_of(&p, g);
    let g = p.set_material(&[base.clone(), solid(Channel::Subsurface, [255, 170, 90])], false).unwrap();
    let wax = idle_frame_of(&p, g);
    let (a, b) = (light_sum(&plain), light_sum(&wax));
    let px = (plain.width * plain.height) as u64;
    // At least two levels per pixel on average in red, warmer than blue.
    assert!(b[0] > a[0] + 2 * px, "no light came through: {a:?} -> {b:?}");
    assert!(b[0] - a[0] > (b[2].saturating_sub(a[2])) * 3 / 2, "the light is not tinted by the map: {a:?} -> {b:?}");
    // Disconnecting it restores the plain render exactly.
    let g = p.set_material(std::slice::from_ref(&base), false).unwrap();
    assert_eq!(idle_frame_of(&p, g).rgba, plain.rgba, "an unconnected subsurface must change nothing");
}

/// The last frame of `generation`, once Godot has gone idle.
fn idle_frame_of(p: &Preview, generation: u32) -> Frame {
    let mut f = wait_frame(p, "generation", |f| f.generation >= generation);
    while let Ok(ev) = p.events().recv_timeout(Duration::from_millis(700)) {
        if let PreviewEvent::Frame(n) = ev { f = n; }
    }
    f
}
