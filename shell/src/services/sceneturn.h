#ifndef SCENETURN_H
#define SCENETURN_H

#include <QObject>

class QQuickWindow;

// Turns the window's content item clockwise by rotation (0, 90, 180 or 270)
// about its top left, sized to the turned window, so the scene stands upright
// on a panel mounted turned.
void turnScene(QQuickWindow *window, int rotation);

/*
 * FirstFrameTurner
 *
 * Application-wide event filter: turns the first QQuickWindow's scene as it
 * is first exposed, after Qt sizes its content item and before its first
 * frame. On eglfs that frame is drawn while the QML that creates the
 * compositor is still loading.
 */
class FirstFrameTurner : public QObject {
    Q_OBJECT

  public:
    explicit FirstFrameTurner(int rotation, QObject *parent = nullptr);

  protected:
    bool eventFilter(QObject *watched, QEvent *event) override;

  private:
    int m_rotation;
};

#endif
