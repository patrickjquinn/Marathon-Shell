#ifndef BB_CASCADES_ANIMATION_H
#define BB_CASCADES_ANIMATION_H

#include <bb/cascades/control.h>
#include <QEasingCurve>
#include <memory>
#include <optional>

class QAbstractAnimation;
class QVariantAnimation;

namespace bb::cascades {

    BB_ENUM(AnimationRepeatCount, Forever = -1);
    BB_ENUM(AnimationState, Stopped, Paused, Playing, Ended);

    class BB_EXPORT AbstractAnimation : public UIObject {
        Q_OBJECT
        BB_PROP(int, delay, Delay, 0);
        BB_PROP(int, repeatCount, RepeatCount, 1);
        BB_PROP(bb::cascades::VisualNode *, target, Target, nullptr);

      public:
        ~AbstractAnimation() override;
        Q_INVOKABLE bool isPlaying() const;
        Q_INVOKABLE bool isStopped() const {
            return !isPlaying();
        }
        Q_INVOKABLE bool isStarted() const {
            return isPlaying();
        }

        // What it moves: its own target, its group's, or what it hangs on.
        VisualNode *effectiveTarget() const;
        // The Qt animation of one run.
        virtual QAbstractAnimation *make() = 0;

      public Q_SLOTS:
        void play();
        void stop();
        void pause();

      Q_SIGNALS:
        void started();
        void stopped();
        void ended();

      protected:
        explicit AbstractAnimation(QObject *parent)
            : UIObject(parent) {}

      private:
        QPointer<QAbstractAnimation> m_running;

        BB_BUILDER(AbstractAnimation, UIObject) {
            BB_BUILDER_BODY(UIObject) BB_BUILD(delay, int, setDelay)
                BB_BUILD(repeatCount, int, setRepeatCount) BB_BUILD(target, VisualNode *, setTarget)
                    BB_BUILD_SIGNAL(onEnded, ended())
        };
    };

    // From one value of a property to another; one left out is where it is.
    class BB_EXPORT AbstractTransition : public AbstractAnimation {
        Q_OBJECT
        BB_PROP(int, duration, Duration, 300);
        BB_PROP(QVariant, easingCurve, EasingCurveVariant, {});

      public:
        QEasingCurve curve() const;
        void         setEasingCurve(StockCurve::Type curve) {
            setEasingCurveVariant(int(curve));
        }
        QAbstractAnimation *make() override;

      protected:
        explicit AbstractTransition(QObject *parent)
            : AbstractAnimation(parent) {}
        struct Part {
            VisualNode::Value    value;
            std::optional<float> from, to;
        };
        virtual QList<Part> parts() const = 0;

        BB_BUILDER(AbstractTransition, AbstractAnimation) {
            BB_BUILDER_BODY(AbstractAnimation) BB_BUILD(duration, int, setDuration)
                BB_BUILD(easingCurve, StockCurve::Type, setEasingCurve)
        };
    };

// A from or to that may be left out.
#define BB_END(name, Name)                                                                         \
    Q_PROPERTY(float name READ name WRITE set##Name NOTIFY name##Changed)                          \
  public:                                                                                          \
    float name() const {                                                                           \
        return m_##name.value_or(0);                                                               \
    }                                                                                              \
    void set##Name(float value) {                                                                  \
        m_##name = value;                                                                          \
        Q_EMIT name##Changed(value);                                                               \
    }                                                                                              \
    Q_SIGNAL void name##Changed(float name);                                                       \
                                                                                                   \
  private:                                                                                         \
    std::optional<float> m_##name

    class BB_EXPORT FadeTransition : public AbstractTransition {
        Q_OBJECT
        BB_END(fromOpacity, FromOpacity);
        BB_END(toOpacity, ToOpacity);

      public:
        explicit FadeTransition(QObject *parent = nullptr)
            : AbstractTransition(parent) {}

      protected:
        QList<Part> parts() const override {
            return {{VisualNode::Opacity, m_fromOpacity, m_toOpacity}};
        }

        BB_BUILDER(FadeTransition, AbstractTransition) {
            BB_BUILDER_BODY(AbstractTransition) BB_BUILD(from, float, setFromOpacity)
                BB_BUILD(to, float, setToOpacity)
        };
        BB_BUILDER_END(FadeTransition);
        static Builder create(VisualNode *target = nullptr) {
            return Builder(new FadeTransition).target(target);
        }
    };

    class BB_EXPORT TranslateTransition : public AbstractTransition {
        Q_OBJECT
        BB_END(fromX, FromX);
        BB_END(toX, ToX);
        BB_END(fromY, FromY);
        BB_END(toY, ToY);

      public:
        explicit TranslateTransition(QObject *parent = nullptr)
            : AbstractTransition(parent) {}

      protected:
        QList<Part> parts() const override {
            return {{VisualNode::TranslationX, m_fromX, m_toX},
                    {VisualNode::TranslationY, m_fromY, m_toY}};
        }

        BB_BUILDER(TranslateTransition, AbstractTransition) {
            BB_BUILDER_BODY(AbstractTransition) BB_BUILD(fromX, float, setFromX)
                BB_BUILD(toX, float, setToX) BB_BUILD(fromY, float, setFromY)
                    BB_BUILD(toY, float, setToY)
        };
        BB_BUILDER_END(TranslateTransition);
        static Builder create(VisualNode *target = nullptr) {
            return Builder(new TranslateTransition).target(target);
        }
    };

    class BB_EXPORT ScaleTransition : public AbstractTransition {
        Q_OBJECT
        BB_END(fromX, FromX);
        BB_END(toX, ToX);
        BB_END(fromY, FromY);
        BB_END(toY, ToY);

      public:
        explicit ScaleTransition(QObject *parent = nullptr)
            : AbstractTransition(parent) {}

      protected:
        QList<Part> parts() const override {
            return {{VisualNode::ScaleX, m_fromX, m_toX}, {VisualNode::ScaleY, m_fromY, m_toY}};
        }

        BB_BUILDER(ScaleTransition, AbstractTransition) {
            BB_BUILDER_BODY(AbstractTransition) BB_BUILD(fromX, float, setFromX)
                BB_BUILD(toX, float, setToX) BB_BUILD(fromY, float, setFromY)
                    BB_BUILD(toY, float, setToY)
        };
        BB_BUILDER_END(ScaleTransition);
        static Builder create(VisualNode *target = nullptr) {
            return Builder(new ScaleTransition).target(target);
        }
    };

    class BB_EXPORT RotateTransition : public AbstractTransition {
        Q_OBJECT
        BB_END(fromAngleZ, FromAngleZ);
        BB_END(toAngleZ, ToAngleZ);

      public:
        explicit RotateTransition(QObject *parent = nullptr)
            : AbstractTransition(parent) {}

      protected:
        QList<Part> parts() const override {
            return {{VisualNode::RotationZ, m_fromAngleZ, m_toAngleZ}};
        }

        BB_BUILDER(RotateTransition, AbstractTransition) {
            BB_BUILDER_BODY(AbstractTransition) BB_BUILD(fromAngleZ, float, setFromAngleZ)
                BB_BUILD(toAngleZ, float, setToAngleZ)
        };
        BB_BUILDER_END(RotateTransition);
        static Builder create(VisualNode *target = nullptr) {
            return Builder(new RotateTransition).target(target);
        }
    };
#undef BB_END

    class BB_EXPORT GroupAnimation : public AbstractAnimation {
        Q_OBJECT
        Q_PROPERTY(QQmlListProperty<QObject> animations READ animationsList CONSTANT)
        Q_CLASSINFO("DefaultProperty", "animations")

      public:
        QList<AbstractAnimation *> animations() const {
            return m_animations;
        }
        void                      add(AbstractAnimation *animation);
        QQmlListProperty<QObject> animationsList();

      protected:
        explicit GroupAnimation(QObject *parent)
            : AbstractAnimation(parent) {}

      private:
        QList<AbstractAnimation *> m_animations;

        BB_BUILDER(GroupAnimation, AbstractAnimation) {
            BB_BUILDER_BODY(AbstractAnimation) BB_BUILD(add, AbstractAnimation *, add)
        };
    };

    class BB_EXPORT SequentialAnimation : public GroupAnimation {
        Q_OBJECT
      public:
        explicit SequentialAnimation(QObject *parent = nullptr)
            : GroupAnimation(parent) {}
        QAbstractAnimation *make() override;

        BB_BUILDER(SequentialAnimation, GroupAnimation) { BB_BUILDER_BODY(GroupAnimation) };
        BB_BUILDER_END(SequentialAnimation);
        static Builder create(VisualNode *target = nullptr) {
            return Builder(new SequentialAnimation).target(target);
        }
    };

    class BB_EXPORT ParallelAnimation : public GroupAnimation {
        Q_OBJECT
      public:
        explicit ParallelAnimation(QObject *parent = nullptr)
            : GroupAnimation(parent) {}
        QAbstractAnimation *make() override;

        BB_BUILDER(ParallelAnimation, GroupAnimation) { BB_BUILDER_BODY(GroupAnimation) };
        BB_BUILDER_END(ParallelAnimation);
        static Builder create(VisualNode *target = nullptr) {
            return Builder(new ParallelAnimation).target(target);
        }
    };

    // The QML type that turns the animation of a property's plain changes
    // off; without a name, of all of them.
    class BB_EXPORT ImplicitAnimationSwitch : public UIObject {
        Q_OBJECT
        BB_PROP(QString, propertyName, PropertyName, {});
        BB_PROP(bool, enabled, Enabled, true);

      public:
        explicit ImplicitAnimationSwitch(QObject *parent = nullptr);
        void componentComplete() override;

      private:
        void apply();
    };

    // The same in C++, for as long as the controller lives.
    class BB_EXPORT ImplicitAnimationController {
      public:
        static ImplicitAnimationController create(VisualNode *node, const QString &property = {});
        ImplicitAnimationController       &enabled(bool enabled);

      private:
        std::shared_ptr<void> m_restore;
        QPointer<VisualNode>  m_node;
        QString               m_property;
    };

}

#endif
