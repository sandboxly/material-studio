# Runs inside a hidden Godot process and streams rendered frames to Material Studio.
# Wire format, app to Godot: one JSON command per line.
# Wire format, Godot to app: 4-byte tag, u32 little-endian header fields, then the payload.
#   "MSHI" len + JSON     renderer information, sent once after connecting
#   "MSFR" w, h, bpp, seq + pixels
extends SceneTree

var peer := StreamPeerTCP.new()
var inbox := PackedByteArray()
var greeted := false
var viewport: SubViewport
var mesh: MeshInstance3D
var material := StandardMaterial3D.new()
var camera: Camera3D
var environment := Environment.new()
var sun: DirectionalLight3D
var sky_material := ProceduralSkyMaterial.new()
var yaw := 0.6
var pitch := -0.35
var distance := 1.7
# The "backlit" environment keeps the sun behind the mesh as the camera orbits.
var backlit := false
var frames_wanted := 0
var seq := 0
var last_applied := 0
var applied_at_last_draw := 0

func _initialize() -> void:
	var args := OS.get_cmdline_user_args()
	var port := int(args[0])
	# Hidden window: --headless has only a dummy renderer, so a real window must exist.
	root.visible = false
	# Draw only through force_draw in _tick. Godot's own loop skips drawing whenever the OS says
	# the window can't draw, which macOS may say at any moment about a hidden window. The
	# preview would then stop updating, with commands still being applied.
	RenderingServer.render_loop_enabled = false
	Engine.max_fps = 60
	viewport = SubViewport.new()
	viewport.size = Vector2i(512, 512)
	viewport.own_world_3d = true
	viewport.msaa_3d = Viewport.MSAA_4X
	viewport.render_target_update_mode = SubViewport.UPDATE_DISABLED
	root.add_child(viewport)
	mesh = MeshInstance3D.new()
	mesh.material_override = material
	viewport.add_child(mesh)
	camera = Camera3D.new()
	viewport.add_child(camera)
	sun = DirectionalLight3D.new()
	sun.shadow_enabled = true
	viewport.add_child(sun)
	var world := WorldEnvironment.new()
	var sky := Sky.new()
	sky.sky_material = sky_material
	# The default updates sky lighting gradually over many frames, but this script stops
	# rendering once the view is idle, which could leave old lighting on screen.
	sky.process_mode = Sky.PROCESS_MODE_QUALITY
	environment.sky = sky
	# A flat neutral backdrop, for judging color. The sky still lights the material.
	environment.background_mode = Environment.BG_COLOR
	environment.background_color = Color(0.22, 0.22, 0.22)
	environment.ambient_light_source = Environment.AMBIENT_SOURCE_SKY
	environment.reflected_light_source = Environment.REFLECTION_SOURCE_SKY
	environment.tonemap_mode = Environment.TONE_MAPPER_FILMIC
	world.environment = environment
	viewport.add_child(world)
	material.texture_filter = BaseMaterial3D.TEXTURE_FILTER_LINEAR_WITH_MIPMAPS_ANISOTROPIC
	set_mesh("sphere")
	set_env("studio")
	update_camera()
	peer.connect_to_host("127.0.0.1", port)
	RenderingServer.frame_post_draw.connect(_after_draw)
	process_frame.connect(_tick)

func _tick() -> void:
	peer.poll()
	match peer.get_status():
		StreamPeerTCP.STATUS_CONNECTING:
			return
		StreamPeerTCP.STATUS_CONNECTED:
			pass
		_:
			# The app went away, possibly by crashing. Never linger as an orphan process.
			quit()
			return
	if not greeted:
		greet()
	# Draw before reading new commands. Godot applies moved nodes later in the tick, so drawing
	# after the commands would show the old camera under the new material's generation.
	if frames_wanted > 0:
		viewport.render_target_update_mode = SubViewport.UPDATE_ONCE
		RenderingServer.force_draw(false) # The hidden window has nothing to present.
	var available := peer.get_available_bytes()
	if available > 0:
		var r := peer.get_data(available)
		inbox.append_array(r[1])
		drain_inbox()
	# Stay responsive to commands without spinning the GPU.
	Engine.max_fps = 60 if frames_wanted > 0 else 20

func greet() -> void:
	greeted = true
	var token := OS.get_environment("MS_PREVIEW_TOKEN")
	var info := JSON.stringify({
		"token": token,
		"method": RenderingServer.get_current_rendering_method(),
		"driver": RenderingServer.get_current_rendering_driver_name(),
		"adapter": RenderingServer.get_video_adapter_name(),
		"version": Engine.get_version_info().string,
	}).to_utf8_buffer()
	var head := PackedByteArray()
	head.resize(8)
	head.encode_u32(0, 0x4948534d) # "MSHI"
	head.encode_u32(4, info.size())
	peer.put_data(head)
	peer.put_data(info)
	frames_wanted = max(frames_wanted, 3) # Keep what set_env asked for at startup.

func drain_inbox() -> void:
	while true:
		var nl := inbox.find(10)
		if nl < 0:
			return
		var line := inbox.slice(0, nl).get_string_from_utf8()
		inbox = inbox.slice(nl + 1)
		var cmd = JSON.parse_string(line)
		if cmd is Dictionary:
			handle(cmd)
		else:
			push_error("preview: bad command: " + line)

func handle(c: Dictionary) -> void:
	match c.get("cmd", ""):
		"material":
			apply_material(c)
		"mesh":
			set_mesh(c["name"])
		"env":
			set_env(c["name"])
		"camera":
			yaw = c["yaw"]
			pitch = c["pitch"]
			distance = c["distance"]
			update_camera()
		"resize":
			viewport.size = Vector2i(int(c["w"]), int(c["h"]))
		"uv":
			material.uv1_scale = Vector3(c["scale"], c["scale"], c["scale"])
		"sync":
			# Labels later frames, so the app knows they include every earlier command.
			last_applied = int(c["generation"])
		"quit":
			quit()
			return
		_:
			push_error("preview: unknown command: " + str(c))
	frames_wanted = max(frames_wanted, 3)

func apply_material(c: Dictionary) -> void:
	# Replaced wholesale so that disconnecting a channel takes effect.
	var uv := material.uv1_scale
	material = StandardMaterial3D.new()
	material.texture_filter = BaseMaterial3D.TEXTURE_FILTER_LINEAR_WITH_MIPMAPS_ANISOTROPIC
	material.uv1_scale = uv
	mesh.material_override = material
	for prop in c["values"]:
		var v = c["values"][prop]
		if v is Array:
			material.set(prop, Color(v[0], v[1], v[2], v[3]))
		else:
			material.set(prop, v)
	for prop in c["textures"]:
		var t: Dictionary = c["textures"][prop]
		var bytes := FileAccess.get_file_as_bytes(t["path"])
		var w := int(t["w"])
		var h := int(t["h"])
		if bytes.size() != w * h * 4:
			push_error("preview: bad texture file for " + prop)
			continue
		var img := Image.create_from_data(w, h, false, Image.FORMAT_RGBA8, bytes)
		img.generate_mipmaps(prop == "normal_texture")
		material.set(prop, ImageTexture.create_from_image(img))
	last_applied = int(c.get("generation", 0))

func set_mesh(name: String) -> void:
	var m: Mesh
	match name:
		"cube":
			m = BoxMesh.new()
		"plane":
			var p := PlaneMesh.new()
			p.size = Vector2(2, 2)
			p.subdivide_width = 128
			p.subdivide_depth = 128
			p.orientation = PlaneMesh.FACE_Z
			m = p
		"cylinder":
			m = CylinderMesh.new()
		"torus":
			m = TorusMesh.new()
		_:
			var s := SphereMesh.new()
			s.radial_segments = 128
			s.rings = 64
			m = s
	mesh.mesh = m

func set_env(name: String) -> void:
	backlit = name == "backlit"
	match name:
		"outdoor":
			sky_material.sky_top_color = Color(0.25, 0.45, 0.85)
			sky_material.sky_horizon_color = Color(0.75, 0.8, 0.9)
			sky_material.ground_bottom_color = Color(0.2, 0.17, 0.13)
			sky_material.ground_horizon_color = Color(0.6, 0.6, 0.55)
			sun.light_energy = 1.4
			sun.light_color = Color(1.0, 0.95, 0.85)
			sun.rotation_degrees = Vector3(-55, 40, 0)
			environment.ambient_light_energy = 1.0
		"sunset":
			sky_material.sky_top_color = Color(0.2, 0.25, 0.5)
			sky_material.sky_horizon_color = Color(1.0, 0.55, 0.3)
			sky_material.ground_bottom_color = Color(0.08, 0.06, 0.08)
			sky_material.ground_horizon_color = Color(0.6, 0.3, 0.2)
			sun.light_energy = 1.2
			sun.light_color = Color(1.0, 0.6, 0.35)
			sun.rotation_degrees = Vector3(-12, 70, 0)
			environment.ambient_light_energy = 0.8
		"backlit":
			# The sun behind the mesh, against the camera (2026-12-08, for the subsurface
			# channel): light coming through thin parts shows only from this side. A dim sky,
			# so the rim's glow reads against the unlit front.
			sky_material.sky_top_color = Color(0.3, 0.31, 0.34)
			sky_material.sky_horizon_color = Color(0.2, 0.2, 0.22)
			sky_material.ground_bottom_color = Color(0.1, 0.1, 0.1)
			sky_material.ground_horizon_color = Color(0.16, 0.16, 0.16)
			sun.light_energy = 2.0
			sun.light_color = Color(1, 0.97, 0.92)
			environment.ambient_light_energy = 0.5
			place_backlight()
		"neutral":
			# Flat light, for judging base color without a strong highlight.
			for prop in ["sky_top_color", "sky_horizon_color", "ground_bottom_color", "ground_horizon_color"]:
				sky_material.set(prop, Color(0.5, 0.5, 0.5))
			sun.light_energy = 0.0
			environment.ambient_light_energy = 1.0
		_:
			sky_material.sky_top_color = Color(0.55, 0.57, 0.62)
			sky_material.sky_horizon_color = Color(0.32, 0.33, 0.36)
			sky_material.ground_bottom_color = Color(0.16, 0.16, 0.16)
			sky_material.ground_horizon_color = Color(0.26, 0.26, 0.26)
			sun.light_energy = 1.1
			sun.light_color = Color(1, 1, 1)
			sun.rotation_degrees = Vector3(-45, 35, 0)
			environment.ambient_light_energy = 0.7
	# Sky radiance is filtered over several frames.
	frames_wanted = max(frames_wanted, 12)

func update_camera() -> void:
	var offset := Vector3(0, 0, distance).rotated(Vector3.RIGHT, pitch).rotated(Vector3.UP, yaw)
	camera.position = offset
	camera.look_at_from_position(offset, Vector3.ZERO, Vector3.UP)
	if backlit:
		place_backlight()

# Aims the sun from behind the mesh toward the camera, a little above the view and turned
# 25 degrees aside, so the lit rim curls round one edge instead of hiding behind the mesh.
func place_backlight() -> void:
	var toward_camera := Vector3(0, 0, 1).rotated(Vector3.UP, yaw + deg_to_rad(25))
	var travel := (toward_camera + Vector3(0, -0.45, 0)).normalized()
	sun.look_at_from_position(Vector3.ZERO, travel, Vector3.UP)

func _after_draw() -> void:
	if frames_wanted <= 0 or peer.get_status() != StreamPeerTCP.STATUS_CONNECTED or not greeted:
		return
	frames_wanted -= 1
	seq += 1
	var img := viewport.get_texture().get_image()
	# Forward+ and Mobile return RGB8, Compatibility returns RGBA8. The header says which.
	var bpp := 4 if img.get_format() == Image.FORMAT_RGBA8 else 3
	if bpp == 3 and img.get_format() != Image.FORMAT_RGB8:
		img.convert(Image.FORMAT_RGB8)
	var head := PackedByteArray()
	head.resize(24)
	head.encode_u32(0, 0x5246534d) # "MSFR"
	head.encode_u32(4, img.get_width())
	head.encode_u32(8, img.get_height())
	head.encode_u32(12, bpp)
	head.encode_u32(16, seq)
	# Forward+ and Mobile return the image from one draw earlier, so a frame can only promise what
	# was applied before the previous draw. Compatibility is simply labelled conservatively.
	head.encode_u32(20, applied_at_last_draw)
	applied_at_last_draw = last_applied
	peer.put_data(head)
	peer.put_data(img.get_data())
