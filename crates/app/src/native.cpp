// The few Qt calls cxx-qt has no bindings for: application start-up, clipboard files, test screenshots.
// Everything else is Rust (src/) and QML (qml/).
#include <QApplication>
#include <QClipboard>
#include <QDir>
#include <QDropEvent>
#include <QFontDatabase>
#include <QIcon>
#include <QImage>
#include <QMimeData>
#include <QAction>
#include <QMenu>
#include <QMetaObject>
#include <QQmlApplicationEngine>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QSystemTrayIcon>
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
    // closing the window hides it; the tray menu or the app launcher opens it again
    QApplication::setQuitOnLastWindowClosed(false);
    QFontDatabase::addApplicationFontFromData(QByteArray(reinterpret_cast<const char *>(font), fontLen));
    QQmlApplicationEngine engine;
    engine.addImportPath(QStringLiteral("qrc:/qt/qml"));
    engine.load(QUrl(QStringLiteral("qrc:/qt/qml/AgentHub/qml/Main.qml")));
    if (engine.rootObjects().isEmpty())
        return 2;
    QObject *root = engine.rootObjects().constFirst();
    QSystemTrayIcon tray;
    QMenu trayMenu;
    QAction *openAction = trayMenu.addAction(QStringLiteral("Open Agent Hub"));
    QAction *quitAction = trayMenu.addAction(QStringLiteral("Quit Agent Hub"));
    auto showWindow = [root]() {
        auto *w = qobject_cast<QQuickWindow *>(root);
        if (!w)
            return;
        if (!w->isVisible())
            w->show();
        if (w->windowState() & Qt::WindowMinimized)
            w->showNormal();
        w->raise();
        w->requestActivate();
    };
    QObject::connect(&trayMenu, &QMenu::triggered, [&](QAction *a) {
        if (a == openAction)
            showWindow();
        else if (a == quitAction && !QMetaObject::invokeMethod(root, "requestQuit", Qt::QueuedConnection))
            QApplication::quit();
    });
    QObject::connect(&tray, &QSystemTrayIcon::activated, [&](QSystemTrayIcon::ActivationReason r) {
        if (r == QSystemTrayIcon::Trigger || r == QSystemTrayIcon::DoubleClick || r == QSystemTrayIcon::MiddleClick)
            showWindow();
    });
    tray.setIcon(QApplication::windowIcon());
    tray.setToolTip(QStringLiteral("Agent Hub"));
    tray.setContextMenu(&trayMenu);
    tray.show();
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

// Test aid: what the window gets when a file manager drags files in over its edge and drops them at (x, y).
extern "C" bool hub_drop_files(const char *urls, int x, int y)
{
    for (QWindow *w : QGuiApplication::topLevelWindows())
        if (auto *q = qobject_cast<QQuickWindow *>(w)) {
            QMimeData data;
            QList<QUrl> list;
            for (const QString &u : QString::fromUtf8(urls).split(QLatin1Char('\n'), Qt::SkipEmptyParts))
                list << QUrl(u);
            // "text:" first: the files as plain text only, as some drag sources send them
            if (QString::fromUtf8(urls).startsWith(QLatin1String("text:")))
                data.setText(QString::fromUtf8(urls).mid(5));
            else
                data.setUrls(list);
            const Qt::DropActions all = Qt::CopyAction | Qt::MoveAction | Qt::LinkAction;
            QDragEnterEvent enter(QPointF(2, 2), all, &data, Qt::LeftButton, Qt::NoModifier);
            QCoreApplication::sendEvent(q, &enter);
            QDragMoveEvent move(QPointF(x, y), all, &data, Qt::LeftButton, Qt::NoModifier);
            QCoreApplication::sendEvent(q, &move);
            QDropEvent drop(QPointF(x, y), all, &data, Qt::NoButton, Qt::NoModifier);
            QCoreApplication::sendEvent(q, &drop);
            return drop.isAccepted();
        }
    return false;
}

// Test aid: saves what our own window shows.
extern "C" bool hub_grab_window(const char *path)
{
    for (QWindow *w : QGuiApplication::topLevelWindows())
        if (auto *q = qobject_cast<QQuickWindow *>(w))
            return q->grabWindow().save(QString::fromUtf8(path));
    return false;
}
