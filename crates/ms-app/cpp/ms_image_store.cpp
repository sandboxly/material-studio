#include "ms_image_store.h"

#include <QtCore/QBuffer>
#include <QtCore/QHash>
#include <QtCore/QMutex>
#include <QtCore/QString>
#include <QtGui/QGuiApplication>
#include <QtGui/QImage>
#include <QtGui/QKeyEvent>
#include <QtGui/QMouseEvent>
#include <QtGui/QWindow>
#include <QtQuick/QQuickImageProvider>
#include <QtQuick/QQuickWindow>
#include <cstring>

namespace {
QMutex g_mutex;
QHash<QString, QImage> g_images;

class Provider : public QQuickImageProvider {
public:
    Provider() : QQuickImageProvider(QQuickImageProvider::Image) {}

    QImage requestImage(const QString& id, QSize* size, const QSize&) override {
        // Ids look like "thumb/12?7": the query only forces QML to reload.
        const QString key = id.section(QLatin1Char('?'), 0, 0);
        QImage img;
        {
            QMutexLocker lock(&g_mutex);
            img = g_images.value(key);
        }
        if (img.isNull()) {
            // Not rendered yet, which is normal: show nothing rather than log a QML warning.
            img = QImage(1, 1, QImage::Format_RGBA8888);
            img.fill(Qt::transparent);
        }
        if (size) *size = img.size();
        return img;
    }
};
}  // namespace

void ms_install_image_provider(QQmlApplicationEngine& engine) {
    engine.addImageProvider(QStringLiteral("ms"), new Provider());  // The engine takes ownership.
}

void ms_set_image(rust::Str key, std::uint32_t width, std::uint32_t height,
                  rust::Slice<const std::uint8_t> rgba) {
    const std::size_t row = std::size_t(width) * 4;
    if (width == 0 || height == 0 || rgba.size() != row * height) return;
    QImage img(int(width), int(height), QImage::Format_RGBA8888);
    for (std::uint32_t y = 0; y < height; ++y) {
        std::memcpy(img.scanLine(int(y)), rgba.data() + row * y, row);
    }
    const QString k = QString::fromUtf8(key.data(), qsizetype(key.size()));
    QMutexLocker lock(&g_mutex);
    g_images.insert(k, img);
}

void ms_clear_images() {
    QMutexLocker lock(&g_mutex);
    g_images.clear();
}

static QWindow* main_window() {
    const auto windows = QGuiApplication::topLevelWindows();
    for (QWindow* w : windows) {
        if (w->isVisible()) return w;
    }
    return nullptr;
}

void ms_send_mouse(std::int32_t kind, double x, double y, std::int32_t button) {
    QWindow* w = main_window();
    if (!w) return;
    static Qt::MouseButtons held = Qt::NoButton;
    const auto b = Qt::MouseButton(button);
    QEvent::Type type = QEvent::MouseMove;
    if (kind == 1) { type = QEvent::MouseButtonPress; held |= b; }
    if (kind == 2) { type = QEvent::MouseButtonRelease; held &= ~Qt::MouseButtons(b); }
    const QPointF p(x, y);
    QMouseEvent ev(type, p, p, w->mapToGlobal(p), kind == 0 ? Qt::NoButton : b, held, Qt::NoModifier);
    QCoreApplication::sendEvent(w, &ev);
}

void ms_send_key(std::int32_t key) {
    QWindow* w = main_window();
    if (!w) return;
    QKeyEvent press(QEvent::KeyPress, key, Qt::NoModifier);
    QCoreApplication::sendEvent(w, &press);
    QKeyEvent release(QEvent::KeyRelease, key, Qt::NoModifier);
    QCoreApplication::sendEvent(w, &release);
}

rust::Vec<std::uint8_t> ms_grab_window(std::int32_t max_size) {
    rust::Vec<std::uint8_t> out;
    auto* w = qobject_cast<QQuickWindow*>(main_window());
    if (!w) return out;
    QImage img = w->grabWindow();
    if (img.isNull()) return out;
    if (img.width() > max_size || img.height() > max_size)
        img = img.scaled(max_size, max_size, Qt::KeepAspectRatio, Qt::SmoothTransformation);
    QByteArray bytes;
    QBuffer buf(&bytes);
    buf.open(QIODevice::WriteOnly);
    if (!img.save(&buf, "PNG")) return out;
    out.reserve(bytes.size());
    for (char c : bytes) out.push_back(static_cast<std::uint8_t>(c));
    return out;
}
