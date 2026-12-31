#ifndef BB_GLOBAL_H
#define BB_GLOBAL_H

#include <QObject>
#include <QPointer>
#include <QQmlListProperty>
#include <QQmlParserStatus>
#include <QString>
#include <QUrl>
#include <QVariant>

#ifdef BB_BUILD_LIBRARY
#define BB_EXPORT Q_DECL_EXPORT
#else
#define BB_EXPORT Q_DECL_IMPORT
#endif

// A Cascades enum: a class that only holds `enum Type`.
#define BB_ENUM(Name, ...)                                                                         \
    class BB_EXPORT Name {                                                                         \
        Q_GADGET                                                                                   \
      public:                                                                                      \
        enum Type {                                                                                \
            __VA_ARGS__                                                                            \
        };                                                                                         \
        Q_ENUM(Type)                                                                               \
    }

// A property with a getter, a setter, a reset and a nameChanged(value) signal.
// Its type is spelled in full, as string-based connections match on it.
#define BB_PROP(Type, name, Name, Default)                                                         \
    Q_PROPERTY(Type name READ name WRITE set##Name RESET reset##Name NOTIFY name##Changed)         \
  public:                                                                                          \
    Type name() const {                                                                            \
        return m_##name;                                                                           \
    }                                                                                              \
    Q_SLOT void set##Name(Type const &name) {                                                      \
        if (m_##name == name)                                                                      \
            return;                                                                                \
        m_##name = name;                                                                           \
        Q_EMIT name##Changed(name);                                                                \
    }                                                                                              \
    Q_SLOT void reset##Name() {                                                                    \
        Type const usual = Default;                                                                \
        set##Name(usual);                                                                          \
    }                                                                                              \
    Q_SIGNAL void name##Changed(Type name);                                                        \
                                                                                                   \
  private:                                                                                         \
    Type m_##name = Default

// The same for a property the layout depends on.
#define BB_LAYOUT_PROP(Type, name, Name, Default)                                                  \
    Q_PROPERTY(Type name READ name WRITE set##Name RESET reset##Name NOTIFY name##Changed)         \
  public:                                                                                          \
    Type name() const {                                                                            \
        return m_##name;                                                                           \
    }                                                                                              \
    Q_SLOT void set##Name(Type const &name) {                                                      \
        if (m_##name == name)                                                                      \
            return;                                                                                \
        m_##name = name;                                                                           \
        invalidateLayout();                                                                        \
        Q_EMIT name##Changed(name);                                                                \
    }                                                                                              \
    Q_SLOT void reset##Name() {                                                                    \
        Type const usual = Default;                                                                \
        set##Name(usual);                                                                          \
    }                                                                                              \
    Q_SIGNAL void name##Changed(Type name);                                                        \
                                                                                                   \
  private:                                                                                         \
    Type m_##name = Default

// The same for a property holding an object, which this object then owns.
#define BB_OBJECT_PROP(Type, name, Name)                                                           \
    Q_PROPERTY(Type *name READ name WRITE set##Name RESET reset##Name NOTIFY name##Changed)        \
  public:                                                                                          \
    Type *name() const {                                                                           \
        return m_##name;                                                                           \
    }                                                                                              \
    Q_SLOT void set##Name(Type *name) {                                                            \
        if (m_##name == name)                                                                      \
            return;                                                                                \
        m_##name = name;                                                                           \
        if (name && !name->parent())                                                               \
            name->setParent(this);                                                                 \
        Q_EMIT name##Changed(name);                                                                \
    }                                                                                              \
    Q_SLOT void reset##Name() {                                                                    \
        set##Name(nullptr);                                                                        \
    }                                                                                              \
    Q_SIGNAL void name##Changed(Type *name);                                                       \
                                                                                                   \
  private:                                                                                         \
    QPointer<Type> m_##name

// Object::create().property(value)...: every class has a TBuilder its
// subclasses' builders extend, written as
//   BB_BUILDER(Class, Base) { BB_BUILDER_BODY(Base) ...methods... };
//   BB_BUILDER_END(Class);
#define BB_BUILDER(Class, Base)                                                                    \
  public:                                                                                          \
    template <typename BuilderType, typename BuiltType>                                            \
    class TBuilder : public Base::template TBuilder<BuilderType, BuiltType>

#define BB_BUILDER_BODY(Base)                                                                      \
  protected:                                                                                       \
    explicit TBuilder(BuiltType *node)                                                             \
        : Base::template TBuilder<BuilderType, BuiltType>(node) {}                                 \
                                                                                                   \
  public:

#define BB_BUILDER_END(Class)                                                                      \
    class Builder : public TBuilder<Builder, Class> {                                              \
      public:                                                                                      \
        explicit Builder(Class *node)                                                              \
            : TBuilder<Builder, Class>(node) {}                                                    \
    }

#define BB_CREATE(Class)                                                                           \
    static Builder create() {                                                                      \
        return Builder(new Class);                                                                 \
    }

#define BB_BUILD(method, Type, Setter)                                                             \
    BuilderType &method(Type value) {                                                              \
        this->instance().Setter(value);                                                            \
        return this->builder();                                                                    \
    }

#define BB_BUILD_SIGNAL(method, signature)                                                         \
    BuilderType &method(const QObject *receiver, const char *slot) {                               \
        return this->connect(SIGNAL(signature), receiver, slot);                                   \
    }

#endif
