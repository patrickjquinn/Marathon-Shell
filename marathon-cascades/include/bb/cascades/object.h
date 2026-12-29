#ifndef BB_CASCADES_OBJECT_H
#define BB_CASCADES_OBJECT_H

#include <bb/cascades/color.h>
#include <bb/cascades/enums.h>

namespace bb::cascades {

    class UIConfig;

    class BB_EXPORT BaseObject : public QObject, public QQmlParserStatus {
        Q_OBJECT
        Q_INTERFACES(QQmlParserStatus)

      public:
        explicit BaseObject(QObject *parent = nullptr);

        void classBegin() override {}
        void componentComplete() override;

        template <typename BuilderType, typename BuiltType>
        class TBuilder {
          protected:
            explicit TBuilder(BuiltType *node)
                : m_node(node) {}
            BuiltType &instance() {
                return *m_node;
            }
            BuilderType &builder() {
                return static_cast<BuilderType &>(*this);
            }

          public:
            operator BuiltType *() const {
                return m_node;
            }
            BuilderType &parent(QObject *parent) {
                m_node->setParent(parent);
                return builder();
            }
            BuilderType &objectName(const QString &name) {
                m_node->setObjectName(name);
                return builder();
            }
            // A QObject parent already decides this.
            BuilderType &autoDeleted(bool = true) {
                return builder();
            }
            BuilderType &connect(const char *signal, const QObject *receiver, const char *slot) {
                QObject::connect(m_node, signal, receiver, slot);
                return builder();
            }
            BuilderType &connect(const QObject *sender, const char *signal, const char *slot) {
                QObject::connect(sender, signal, m_node, slot);
                return builder();
            }

          private:
            BuiltType *m_node;
        };

      Q_SIGNALS:
        void creationCompleted();
    };

    class BB_EXPORT AccessibilityProperties : public BaseObject {
        Q_OBJECT
        BB_PROP(QString, name, Name, {});
        BB_PROP(QString, description, Description, {});
        BB_PROP(QObject *, labelledBy, LabelledBy, nullptr);
        BB_PROP(bb::cascades::A11yRole::Type, role, Role, A11yRole::Default);
        Q_PROPERTY(QQmlListProperty<QObject> objects READ objects CONSTANT)
        Q_CLASSINFO("DefaultProperty", "objects")

      public:
        explicit AccessibilityProperties(QObject *parent = nullptr)
            : BaseObject(parent) {}
        QQmlListProperty<QObject> objects() {
            return {this, &m_objects};
        }

      private:
        QList<QObject *> m_objects;
    };

    class BB_EXPORT UIObject : public BaseObject {
        Q_OBJECT
        Q_PROPERTY(QObject *parent READ parent CONSTANT)
        Q_PROPERTY(QQmlListProperty<QObject> attachedObjects READ attachedObjectsList CONSTANT)
        Q_PROPERTY(bb::cascades::UIConfig *ui READ ui CONSTANT)
        Q_PROPERTY(bb::cascades::AccessibilityProperties *accessibility READ accessibility CONSTANT)

      public:
        explicit UIObject(QObject *parent = nullptr);

        UIConfig                *ui() const;
        AccessibilityProperties *accessibility();
        bool                     hasAccessibility() const {
            return m_accessibility;
        }

        QList<QObject *> attachedObjects() const {
            return m_attachedObjects;
        }
        void                      addAttachedObject(QObject *object);
        QQmlListProperty<QObject> attachedObjectsList();

      Q_SIGNALS:
        void attachedObjectAdded(QObject *object);

      private:
        AccessibilityProperties *m_accessibility = nullptr;
        QList<QObject *>         m_attachedObjects;

        BB_BUILDER(UIObject,
                   BaseObject){BB_BUILDER_BODY(BaseObject) BuilderType &
                               attach(QObject * object){this->instance().addAttachedObject(object);
        return this->builder();
    }
};
}
;

class BB_EXPORT UIPalette : public QObject {
    Q_OBJECT
    Q_PROPERTY(bb::cascades::Color background READ background NOTIFY changed)
    Q_PROPERTY(bb::cascades::Color plain READ plain NOTIFY changed)
    Q_PROPERTY(bb::cascades::Color plainBase READ plainBase NOTIFY changed)
    Q_PROPERTY(bb::cascades::Color primary READ primary NOTIFY changed)
    Q_PROPERTY(bb::cascades::Color primaryBase READ primaryBase NOTIFY changed)
    Q_PROPERTY(bb::cascades::Color primaryDark READ primaryDark NOTIFY changed)
    Q_PROPERTY(bb::cascades::Color primarySoft READ primarySoft NOTIFY changed)
    Q_PROPERTY(bb::cascades::Color text READ text NOTIFY changed)
    Q_PROPERTY(bb::cascades::Color textOnPlain READ text NOTIFY changed)
    Q_PROPERTY(bb::cascades::Color textOnPrimary READ textOnPrimary NOTIFY changed)
    Q_PROPERTY(bb::cascades::Color textPrimary READ primary NOTIFY changed)
    Q_PROPERTY(bb::cascades::Color secondaryTextOnPlain READ secondaryText NOTIFY changed)
    Q_PROPERTY(bb::cascades::Color secondaryTextOnPrimary READ textOnPrimary NOTIFY changed)
    Q_PROPERTY(bb::cascades::Color secondaryTextOnPrimaryDark READ textOnPrimary NOTIFY changed)

  public:
    explicit UIPalette(QObject *parent = nullptr);

    Color background() const;
    Color plain() const;
    Color plainBase() const;
    Color primary() const;
    Color primaryBase() const;
    Color primaryDark() const;
    Color primarySoft() const;
    Color text() const;
    Color textOnPlain() const {
        return text();
    }
    Color textOnPrimary() const;
    Color secondaryText() const;
    Color secondaryTextOnPlain() const {
        return secondaryText();
    }

  Q_SIGNALS:
    void changed();
};

// Design units: a tenth of the narrowest BlackBerry 10 layout's ninety,
// about 0.6 mm, whatever the screen's density.
class BB_EXPORT UIConfig : public QObject {
    Q_OBJECT
    Q_PROPERTY(bb::cascades::UIPalette *palette READ palette CONSTANT)
    Q_PROPERTY(float dduFactor READ dduFactor NOTIFY dduFactorChanged)

  public:
    explicit UIConfig(QObject *parent = nullptr);

    Q_INVOKABLE float du(float units) const;
    Q_INVOKABLE float sdu(float units) const;
    Q_INVOKABLE float px(float pixels) const {
        return pixels;
    }
    Q_INVOKABLE float ddu(float units) const {
        return sdu(units);
    }
    float      dduFactor() const;
    UIPalette *palette() const {
        return m_palette;
    }

  Q_SIGNALS:
    void dduFactorChanged(float dduFactor);

  private:
    UIPalette *m_palette;
};
}

#endif
