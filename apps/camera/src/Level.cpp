// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: Apache-2.0
#include "Level.h"

#include <QDir>
#include <QFile>
#include <cmath>

namespace {
    constexpr int    kInterval  = 66;
    constexpr double kSmoothing = 0.3;

    QByteArray       readFile(const QString &path) {
        QFile file(path);
        return file.open(QIODevice::ReadOnly) ? file.readAll().trimmed() : QByteArray();
    }
}

Level::Level(QObject *parent)
    : QObject(parent) {
    const QDir        root(QStringLiteral("/sys/bus/iio/devices"));
    const QStringList names = root.entryList(QDir::Dirs | QDir::NoDotAndDotDot, QDir::Name);
    for (const QString &name : names) {
        const QString dir = root.filePath(name);
        if (!QFile::exists(dir + "/in_accel_x_raw"))
            continue;
        m_files = {dir + "/in_accel_x_raw", dir + "/in_accel_y_raw", dir + "/in_accel_z_raw"};
        // "a, b, c; d, e, f; g, h, i", rows first, under one of these names.
        QList<QByteArray> rows;
        for (const char *name : {"/mount_matrix", "/in_mount_matrix", "/in_accel_mount_matrix"}) {
            if (rows.size() != 3)
                rows = readFile(dir + QLatin1String(name)).split(';');
        }
        if (rows.size() == 3) {
            std::array<double, 9> matrix{};
            bool                  ok = true;
            for (int r = 0; r < 3 && ok; ++r) {
                const QList<QByteArray> values = rows.at(r).split(',');
                ok                             = values.size() == 3;
                for (int c = 0; c < 3 && ok; ++c)
                    matrix[r * 3 + c] = values.at(c).trimmed().toDouble(&ok);
            }
            if (ok)
                m_matrix = matrix;
        }
        break;
    }
    m_timer.setInterval(kInterval);
    connect(&m_timer, &QTimer::timeout, this, &Level::sample);
}

bool Level::active() const {
    return m_timer.isActive();
}

void Level::setActive(bool active) {
    if (active == m_timer.isActive() || (active && !available()))
        return;
    if (active) {
        m_settled = false;
        m_timer.start();
    } else {
        m_timer.stop();
    }
    emit activeChanged();
}

bool Level::available() const {
    return !m_files[0].isEmpty();
}

qreal Level::roll() const {
    return m_roll;
}

bool Level::flat() const {
    return m_flat;
}

void Level::sample() {
    std::array<double, 3> raw{};
    for (int i = 0; i < 3; ++i) {
        bool ok = false;
        raw[i]  = readFile(m_files[i]).toDouble(&ok);
        if (!ok)
            return;
    }
    for (std::size_t r = 0; r < 3; ++r) {
        const double value =
            m_matrix[r * 3] * raw[0] + m_matrix[r * 3 + 1] * raw[1] + m_matrix[r * 3 + 2] * raw[2];
        m_gravity[r] = m_settled ? m_gravity[r] + kSmoothing * (value - m_gravity[r]) : value;
    }
    m_settled = true;
    // Upright, the mounted y axis reads -g (as iio-sensor-proxy takes it).
    const double x = m_gravity[0], y = m_gravity[1], z = m_gravity[2];
    const double inPlane = std::hypot(x, y);
    m_flat               = inPlane < std::abs(z) * 0.5;
    m_roll               = std::atan2(x, -y) * 180.0 / M_PI;
    emit changed();
}
