// The few Qt calls cxx-qt has no bindings for: application start-up, clipboard files, test screenshots.
// Everything else is Rust (src/) and QML (qml/).
#include <QApplication>
#include <QClipboard>
#include <QDir>
#include <QFontDatabase>
#include <QIcon>
#include <QImage>
#include <QMimeData>
#include <QQmlApplicationEngine>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QUrl>
#include <dlfcn.h>

// Qt WebEngine is used from QML only; the system has its runtime library but not its headers.
static bool initWebEngine()
{
    void *lib = dlopen("libQt6WebEngineQuick.so.6", RTLD_NOW | RTLD_GLOBAL);
    if (!lib)
        return false;
    auto init = reinterpret_cast<void (*)()>(dlsym(lib, "_ZN16QtWebEngineQuick10initializeEv"));
    if (init)
        init();
    return init != nullptr;
}

extern "C" int hub_run_gui(int argc, char **argv, const char *iconPath, const uchar *font, int fontLen)
{
    if (!initWebEngine())
        qWarning("Qt WebEngine is not installed: the ArtCraft apps can't be shown in the window");
    QQuickStyle::setStyle(QStringLiteral("Basic"));
    QApplication app(argc, argv);
    QApplication::setApplicationName(QStringLiteral("agent-hub"));
    QApplication::setApplicationDisplayName(QStringLiteral("Agent Hub"));
    QApplication::setDesktopFileName(QStringLiteral("agent-hub"));
    QApplication::setWindowIcon(QIcon::fromTheme(QStringLiteral("agent-hub"), QIcon(QString::fromUtf8(iconPath))));
    QFontDatabase::addApplicationFontFromData(QByteArray(reinterpret_cast<const char *>(font), fontLen));
    QQmlApplicationEngine engine;
    engine.addImportPath(QStringLiteral("qrc:/qt/qml"));
    engine.load(QUrl(QStringLiteral("qrc:/qt/qml/AgentHub/qml/Main.qml")));
    if (engine.rootObjects().isEmpty())
        return 2;
    return QApplication::exec();
}

extern "C" void hub_set_clipboard(const char *text)
{
    QGuiApplication::clipboard()->setText(QString::fromUtf8(text));
}

// Files (or a picture, saved as PNG in `dir`) on the clipboard, as newline-separated file URLs.
extern "C" char *hub_clipboard_files(const char *dir)
{
    const QMimeData *m = QGuiApplication::clipboard()->mimeData();
    QStringList out;
    if (m && m->hasUrls()) {
        for (const QUrl &u : m->urls())
            if (u.isLocalFile())
                out << u.toString(QUrl::FullyEncoded);
    } else if (m && m->hasImage() && !m->hasText()) {
        const QString path = QDir(QString::fromUtf8(dir)).filePath(QStringLiteral("pasted-image.png"));
        if (qvariant_cast<QImage>(m->imageData()).save(path))
            out << QUrl::fromLocalFile(path).toString(QUrl::FullyEncoded);
    }
    return strdup(out.join(QLatin1Char('\n')).toUtf8().constData());
}

// Test aid: saves what our own window shows.
extern "C" bool hub_grab_window(const char *path)
{
    for (QWindow *w : QGuiApplication::topLevelWindows())
        if (auto *q = qobject_cast<QQuickWindow *>(w))
            return q->grabWindow().save(QString::fromUtf8(path));
    return false;
}
