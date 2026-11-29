// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: Apache-2.0
#pragma once

#include <QObject>
#include <QString>
#include <QTimer>
#include <QtQmlIntegration/qqmlintegration.h>
#include <array>

// How far the phone leans in the plane of its screen, from the IIO
// accelerometer (which the sandbox shows read-only), read while active.
class Level : public QObject {
    Q_OBJECT
    QML_ELEMENT

    Q_PROPERTY(bool active READ active WRITE setActive NOTIFY activeChanged)
    Q_PROPERTY(bool available READ available CONSTANT)
    // Clockwise degrees from upright, -180..180.
    Q_PROPERTY(qreal roll READ roll NOTIFY changed)
    // Lying face up or down: the lean means nothing.
    Q_PROPERTY(bool flat READ flat NOTIFY changed)

  public:
    explicit Level(QObject *parent = nullptr);

    bool  active() const;
    void  setActive(bool active);
    bool  available() const;
    qreal roll() const;
    bool  flat() const;

  signals:
    void activeChanged();
    void changed();

  private:
    void                   sample();

    QTimer                 m_timer;
    std::array<QString, 3> m_files;
    std::array<double, 9>  m_matrix{1, 0, 0, 0, 1, 0, 0, 0, 1};
    std::array<double, 3>  m_gravity{};
    bool                   m_settled = false;
    qreal                  m_roll    = 0;
    bool                   m_flat    = false;
};
