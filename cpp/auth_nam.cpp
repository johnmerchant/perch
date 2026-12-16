#include "perch/cpp/auth_nam.h"

#include <QtCore/QMutex>
#include <QtCore/QUrl>
#include <QtNetwork/QNetworkAccessManager>
#include <QtNetwork/QNetworkRequest>
#include <QtQml/QQmlNetworkAccessManagerFactory>

namespace perch {
namespace {

// QML creates network managers on its loader threads, so guard the state.
QMutex mutex;
QUrl authOrigin;
QByteArray authHeader;

bool sameOrigin(const QUrl& a, const QUrl& b)
{
    return a.scheme() == b.scheme() && a.host() == b.host()
        && a.port(a.scheme() == QLatin1String("https") ? 443 : 80)
        == b.port(b.scheme() == QLatin1String("https") ? 443 : 80);
}

class AuthNetworkAccessManager : public QNetworkAccessManager {
public:
    using QNetworkAccessManager::QNetworkAccessManager;

protected:
    QNetworkReply* createRequest(Operation op, const QNetworkRequest& request,
                                 QIODevice* outgoingData) override
    {
        QNetworkRequest authed(request);
        {
            QMutexLocker lock(&mutex);
            if (!authHeader.isEmpty() && sameOrigin(request.url(), authOrigin))
                authed.setRawHeader("Authorization", authHeader);
        }
        return QNetworkAccessManager::createRequest(op, authed, outgoingData);
    }
};

class AuthFactory : public QQmlNetworkAccessManagerFactory {
public:
    QNetworkAccessManager* create(QObject* parent) override
    {
        return new AuthNetworkAccessManager(parent);
    }
};

} // namespace

void set_qml_auth(rust::Str origin, rust::Str token)
{
    QMutexLocker lock(&mutex);
    authOrigin = QUrl(QString::fromUtf8(origin.data(), origin.size()));
    authHeader = token.empty()
        ? QByteArray()
        : QByteArrayLiteral("Bearer ") + QByteArray(token.data(), token.size());
}

void install_auth_factory(QQmlApplicationEngine& engine)
{
    // The engine takes ownership of neither; the factory lives for the program.
    static AuthFactory factory;
    engine.setNetworkAccessManagerFactory(&factory);
}

} // namespace perch
