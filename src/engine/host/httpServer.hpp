#pragma once

#include "cadmEncoder.hpp"
#include "engineCommon.hpp"

#ifdef _WIN32
#include <winsock2.h>
#include <ws2tcpip.h>
using ff_socket_t = SOCKET;
constexpr ff_socket_t FF_INVALID_SOCK = INVALID_SOCKET;
inline void ff_close_sock(ff_socket_t s) { closesocket(s); }
#else
#include <arpa/inet.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <sys/socket.h>
#include <unistd.h>
using ff_socket_t = int;
constexpr ff_socket_t FF_INVALID_SOCK = -1;
inline void ff_close_sock(ff_socket_t s) { ::close(s); }
#endif

#include <algorithm>
#include <array>
#include <cctype>
#include <cstdint>
#include <cstring>
#include <functional>
#include <iostream>
#include <sstream>
#include <string>
#include <thread>
#include <unordered_map>
#include <vector>

namespace ff {

struct HttpRequest {
    std::string method;
    std::string path;
    std::unordered_map<std::string, std::string> headers;
    std::string body;

    std::string header(const std::string& key_lower) const {
        auto it = headers.find(key_lower);
        return it == headers.end() ? std::string{} : it->second;
    }
};

struct HttpResponse {
    int status = 200;
    std::string status_text = "OK";
    std::string content_type = "application/octet-stream";
    std::vector<std::pair<std::string, std::string>> extra_headers;
    std::vector<uint8_t> body;

    static HttpResponse text(int code, const std::string& statusText, const std::string& payload) {
        HttpResponse r;
        r.status = code;
        r.status_text = statusText;
        r.content_type = "text/plain";
        r.body.assign(payload.begin(), payload.end());
        return r;
    }

    static HttpResponse binary(
        std::vector<uint8_t> data,
        std::vector<std::pair<std::string, std::string>> headers = {}
    ) {
        HttpResponse r;
        r.status = 200;
        r.status_text = "OK";
        r.content_type = "application/octet-stream";
        r.extra_headers = std::move(headers);
        r.body = std::move(data);
        return r;
    }
};

class MiniHttpServer {
public:
    using Handler = std::function<HttpResponse(const HttpRequest&)>;

    bool serve(const std::string& host, uint16_t port, const std::string& auth_token, Handler handler) {
#ifdef _WIN32
        WSADATA wsa{};
        if (WSAStartup(MAKEWORD(2, 2), &wsa) != 0) {
            std::cerr << "[freeFOAMEngine] WSAStartup failed\n";
            return false;
        }
#endif
        ff_socket_t listen_sock = ::socket(AF_INET, SOCK_STREAM, IPPROTO_TCP);
        if (listen_sock == FF_INVALID_SOCK) {
#ifdef _WIN32
            WSACleanup();
#endif
            return false;
        }

        int opt = 1;
        setsockopt(listen_sock, SOL_SOCKET, SO_REUSEADDR, reinterpret_cast<const char*>(&opt), sizeof(opt));

        sockaddr_in addr{};
        addr.sin_family = AF_INET;
        addr.sin_port = htons(port);
        inet_pton(AF_INET, host.c_str(), &addr.sin_addr);

        if (::bind(listen_sock, reinterpret_cast<sockaddr*>(&addr), sizeof(addr)) != 0) {
            std::cerr << "[freeFOAMEngine] bind(" << host << ":" << port << ") failed\n";
            ff_close_sock(listen_sock);
#ifdef _WIN32
            WSACleanup();
#endif
            return false;
        }

        if (::listen(listen_sock, SOMAXCONN) != 0) {
            ff_close_sock(listen_sock);
#ifdef _WIN32
            WSACleanup();
#endif
            return false;
        }

        std::cout << "[freeFOAMEngine] listening on http://" << host << ":" << port << std::endl;

        while (true) {
            ff_socket_t client = ::accept(listen_sock, nullptr, nullptr);
            if (client == FF_INVALID_SOCK) continue;
            int nodelay = 1;
            setsockopt(client, IPPROTO_TCP, TCP_NODELAY, reinterpret_cast<const char*>(&nodelay), sizeof(nodelay));
            std::thread([client, handler, auth_token]() {
                try {
                    handle_connection(client, auth_token, handler);
                } catch (...) {
                }
                ff_close_sock(client);
            }).detach();
        }
    }

private:
    static std::string trim(const std::string& s) {
        return trimStr(s);
    }

    static void handle_connection(ff_socket_t sock, const std::string& auth_token, const Handler& handler) {
        std::string buffer;
        char chunk[8192];

        while (true) {
            size_t header_end = std::string::npos;
            size_t content_length = 0;
            bool keep_alive = true;
            std::unordered_map<std::string, std::string> headers;

            while (true) {
                header_end = buffer.find("\r\n\r\n");
                if (header_end != std::string::npos) {
                    if (headers.empty()) {
                        bool expect_continue = false;
                        std::istringstream hss(buffer.substr(0, header_end));
                        std::string line;
                        std::getline(hss, line);
                        while (std::getline(hss, line)) {
                            auto colon = line.find(':');
                            if (colon == std::string::npos) continue;
                            std::string k = trim(line.substr(0, colon));
                            for (char& c : k) c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
                            std::string v = trim(line.substr(colon + 1));
                            headers[k] = v;
                            if (k == "content-length") {
                                try { content_length = static_cast<size_t>(std::stoull(v)); } catch (...) {}
                            } else if (k == "connection") {
                                std::string lv = v;
                                for (char& c : lv) c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
                                if (lv.find("close") != std::string::npos) keep_alive = false;
                            } else if (k == "expect") {
                                std::string lv = v;
                                for (char& c : lv) c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
                                if (lv.find("100-continue") != std::string::npos) expect_continue = true;
                            }
                        }
                        if (expect_continue && buffer.size() < header_end + 4 + content_length) {
                            const char* cont = "HTTP/1.1 100 Continue\r\n\r\n";
                            send_all(sock, cont, std::strlen(cont));
                        }
                    }
                    if (buffer.size() >= header_end + 4 + content_length) break;
                }

                int n = ::recv(sock, chunk, sizeof(chunk), 0);
                if (n <= 0) return;
                buffer.append(chunk, n);
            }

            HttpRequest req;
            std::istringstream req_line(buffer.substr(0, buffer.find("\r\n")));
            req_line >> req.method >> req.path;
            req.headers = std::move(headers);
            req.body = buffer.substr(header_end + 4, content_length);
            buffer.erase(0, header_end + 4 + content_length);

            HttpResponse resp;
            if (req.method == "OPTIONS") {
                resp = HttpResponse::text(204, "No Content", "");
            } else if (!auth_token.empty() && req.path != "/api/health" && req.header("x-freefoam-token") != auth_token) {
                resp = HttpResponse::text(401, "Unauthorized", "invalid token");
            } else {
                try {
                    resp = handler(req);
                } catch (const std::exception& e) {
                    resp = HttpResponse::text(500, "Internal Server Error", e.what());
                } catch (...) {
                    resp = HttpResponse::text(500, "Internal Server Error", "unhandled engine exception");
                }
            }

            std::ostringstream oss;
            oss << "HTTP/1.1 " << resp.status << " " << resp.status_text << "\r\n"
                << "Content-Type: " << resp.content_type << "\r\n"
                << "Content-Length: " << resp.body.size() << "\r\n"
                << "Access-Control-Allow-Origin: *\r\n"
                << "Access-Control-Allow-Headers: Content-Type, X-FreeFOAM-Token, X-File-Name\r\n";
            for (const auto& kv : resp.extra_headers) {
                oss << kv.first << ": " << kv.second << "\r\n";
            }
            oss << "Connection: " << (keep_alive ? "keep-alive" : "close") << "\r\n\r\n";
            const std::string hdr = oss.str();

            if (resp.body.size() <= 262144) {
                std::string combined;
                combined.reserve(hdr.size() + resp.body.size());
                combined.append(hdr);
                if (!resp.body.empty()) {
                    combined.append(reinterpret_cast<const char*>(resp.body.data()), resp.body.size());
                }
                if (!send_all(sock, combined.data(), combined.size())) return;
            } else {
                if (!send_all(sock, hdr.data(), hdr.size())) return;
                if (!send_all(sock, reinterpret_cast<const char*>(resp.body.data()), resp.body.size())) return;
            }
            if (!keep_alive) return;
        }
    }

    static bool send_all(ff_socket_t sock, const char* data, size_t len) {
        size_t sent = 0;
        while (sent < len) {
            int n = ::send(sock, data + sent, static_cast<int>(len - sent), 0);
            if (n <= 0) return false;
            sent += static_cast<size_t>(n);
        }
        return true;
    }
};

}
