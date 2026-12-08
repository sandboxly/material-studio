#pragma once
#include <QtQml/QQmlApplicationEngine>
#include <cstdint>
#include "rust/cxx.h"

// QML can only display images through a C++ provider, so this is the one place the app needs
// hand-written C++. Images are stored by key and may be set from any thread.
void ms_install_image_provider(QQmlApplicationEngine& engine);
void ms_set_image(rust::Str key, std::uint32_t width, std::uint32_t height, rust::Slice<const std::uint8_t> rgba);
void ms_clear_images();

// Delivers real input events to the window, so the UI test exercises actual mouse handling.
void ms_send_mouse(std::int32_t kind, double x, double y, std::int32_t button);
void ms_send_key(std::int32_t key);

// PNG of the window, at most max_size pixels wide or tall; empty on failure. Renders on demand,
// so it works while the window is covered.
rust::Vec<std::uint8_t> ms_grab_window(std::int32_t max_size);
