#include <bb/cascades/animation.h>
#include "node.h"
#include "runtime.h"
#include "style.h"

#include <QParallelAnimationGroup>
#include <QPauseAnimation>
#include <QSequentialAnimationGroup>
#include <QVariantAnimation>

namespace bb::cascades {

    AbstractAnimation::~AbstractAnimation() {
        delete m_running;
    }

    VisualNode *AbstractAnimation::effectiveTarget() const {
        for (const QObject *object = this; object; object = object->parent()) {
            if (const auto *animation = qobject_cast<const AbstractAnimation *>(object)) {
                if (animation->target())
                    return animation->target();
            } else if (auto *node = qobject_cast<const VisualNode *>(object)) {
                return const_cast<VisualNode *>(node);
            }
        }
        return nullptr;
    }

    bool AbstractAnimation::isPlaying() const {
        return m_running && m_running->state() == QAbstractAnimation::Running;
    }

    void AbstractAnimation::play() {
        if (m_running && m_running->state() == QAbstractAnimation::Paused) {
            m_running->resume();
            return;
        }
        delete m_running;
        Runtime::keep(this);
        auto *run = new QSequentialAnimationGroup(this);
        if (delay() > 0)
            run->addPause(delay());
        QAbstractAnimation *body = make();
        body->setLoopCount(repeatCount());
        run->addAnimation(body);
        connect(run, &QAbstractAnimation::finished, this, [this] {
            // A handler may play it again.
            m_running->deleteLater();
            m_running = nullptr;
            Q_EMIT ended();
        });
        m_running = run;
        Q_EMIT started();
        if (m_running == run)
            run->start();
    }

    void AbstractAnimation::stop() {
        if (!m_running)
            return;
        delete m_running;
        Q_EMIT stopped();
    }

    void AbstractAnimation::pause() {
        if (m_running)
            m_running->pause();
    }

    QEasingCurve AbstractTransition::curve() const {
        // In StockCurve's order.
        static constexpr QEasingCurve::Type curves[] = {
            QEasingCurve::Linear,       QEasingCurve::InCubic,   QEasingCurve::OutCubic,
            QEasingCurve::InOutCubic,   QEasingCurve::InElastic, QEasingCurve::OutElastic,
            QEasingCurve::InOutElastic, QEasingCurve::InBounce,  QEasingCurve::OutBounce,
            QEasingCurve::InOutBounce,  QEasingCurve::InQuad,    QEasingCurve::OutQuad,
            QEasingCurve::InOutQuad,    QEasingCurve::InQuart,   QEasingCurve::OutQuart,
            QEasingCurve::InOutQuart,   QEasingCurve::InQuint,   QEasingCurve::OutQuint,
            QEasingCurve::InOutQuint,   QEasingCurve::InSine,    QEasingCurve::OutSine,
            QEasingCurve::InOutSine,    QEasingCurve::InCirc,    QEasingCurve::OutCirc,
            QEasingCurve::InOutCirc,    QEasingCurve::InExpo,    QEasingCurve::OutExpo,
            QEasingCurve::InOutExpo,    QEasingCurve::InElastic, QEasingCurve::OutElastic,
            QEasingCurve::InOutElastic, QEasingCurve::InBack,    QEasingCurve::OutBack,
            QEasingCurve::InOutBack,    QEasingCurve::InBounce,  QEasingCurve::OutBounce,
            QEasingCurve::InOutBounce,  QEasingCurve::InQuad,    QEasingCurve::OutQuad,
            QEasingCurve::InOutQuad};
        static_assert(std::size(curves) == StockCurve::EaseInOut + 1);
        const QVariant value = easingCurve();
        if (value.metaType() == QMetaType::fromType<QEasingCurve>())
            return value.toEasingCurve();
        const int index = value.toInt();
        return value.isValid() && index >= 0 && index < int(std::size(curves)) ?
            curves[index] :
            QEasingCurve::OutCubic;
    }

    QAbstractAnimation *AbstractTransition::make() {
        auto       *group  = new QParallelAnimationGroup;
        VisualNode *target = effectiveTarget();
        if (!target) {
            qCWarning(lcCascades) << metaObject()->className() << "has no target";
            return group;
        }
        for (const Part &part : parts()) {
            if (!part.from && !part.to)
                continue;
            auto *animation = new QVariantAnimation(group);
            animation->setDuration(Style::instance()->ms(duration()));
            animation->setEasingCurve(curve());
            const auto value = part.value;
            const auto from = part.from, to = part.to;
            // It starts where the node is by then, unless it says where.
            QObject::connect(
                animation, &QAbstractAnimation::stateChanged, target,
                [=](QAbstractAnimation::State now, QAbstractAnimation::State before) {
                    if (now != QAbstractAnimation::Running || before != QAbstractAnimation::Stopped)
                        return;
                    const float at = static_cast<NodeItem *>(target->item())->shown(value);
                    animation->setStartValue(from.value_or(at));
                    animation->setEndValue(to.value_or(at));
                });
            QObject::connect(animation, &QVariantAnimation::valueChanged, target,
                             [=](const QVariant &now) {
                                 if (now.isValid())
                                     target->setValue(value, now.toFloat(), false);
                             });
            group->addAnimation(animation);
        }
        return group;
    }

    void GroupAnimation::add(AbstractAnimation *animation) {
        animation->setParent(this);
        m_animations << animation;
    }

    QQmlListProperty<QObject> GroupAnimation::animationsList() {
        return listProperty<GroupAnimation, AbstractAnimation, &GroupAnimation::add,
                            &GroupAnimation::animations>(this);
    }

    namespace {
        void fill(QAnimationGroup *group, const QList<AbstractAnimation *> &animations) {
            for (AbstractAnimation *animation : animations) {
                auto *step = new QSequentialAnimationGroup(group);
                if (animation->delay() > 0)
                    step->addPause(animation->delay());
                QAbstractAnimation *body = animation->make();
                body->setLoopCount(animation->repeatCount());
                step->addAnimation(body);
                QObject::connect(step, &QAbstractAnimation::finished, animation,
                                 &AbstractAnimation::ended);
                group->addAnimation(step);
            }
        }
    }

    QAbstractAnimation *SequentialAnimation::make() {
        auto *group = new QSequentialAnimationGroup;
        fill(group, animations());
        return group;
    }

    QAbstractAnimation *ParallelAnimation::make() {
        auto *group = new QParallelAnimationGroup;
        fill(group, animations());
        return group;
    }

    ImplicitAnimationSwitch::ImplicitAnimationSwitch(QObject *parent)
        : UIObject(parent) {
        connect(this, &ImplicitAnimationSwitch::enabledChanged, this,
                &ImplicitAnimationSwitch::apply);
    }

    void ImplicitAnimationSwitch::componentComplete() {
        apply();
        UIObject::componentComplete();
    }

    void ImplicitAnimationSwitch::apply() {
        if (auto *node = qobject_cast<VisualNode *>(parent()))
            node->setImplicitAnimation(propertyName(), enabled());
    }

    ImplicitAnimationController ImplicitAnimationController::create(VisualNode    *node,
                                                                    const QString &property) {
        ImplicitAnimationController controller;
        controller.m_node     = node;
        controller.m_property = property;
        return controller;
    }

    ImplicitAnimationController &ImplicitAnimationController::enabled(bool enabled) {
        if (!m_node)
            return *this;
        m_node->setImplicitAnimation(m_property, enabled);
        m_restore =
            std::shared_ptr<void>(nullptr, [node = m_node, property = m_property, enabled](void *) {
                if (node)
                    node->setImplicitAnimation(property, !enabled);
            });
        return *this;
    }

}
