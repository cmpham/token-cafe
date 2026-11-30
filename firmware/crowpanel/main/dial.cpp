#include "dial.hpp"
#include "cJSON.h"
#include <algorithm>
#include <cmath>
#include <cstdio>

namespace {
constexpr uint32_t white = 0xf4f7f8, amber = 0xffbb71, mint = 0xa7f0bb;
const lgfx::IFont *small = &fonts::Font2;
const lgfx::IFont *body = &fonts::FreeSansBold9pt7b;
const auto title_font = &fonts::FreeSansBold12pt7b;
const auto large = &fonts::FreeSansBold24pt7b;
constexpr float rad = 0.01745329252f;
int bounded(int n, int length) {
    return std::max(0, std::min(n, length - 1));
}
int ix(float angle, float radius) {
    return std::lround(180 + radius * std::sin(angle * rad));
}
int iy(float angle, float radius) {
    return std::lround(180 - radius * std::cos(angle * rad));
}
float bearing(int x, int y) {
    return std::atan2(float(x - 180), float(180 - y)) / rad;
}
uint32_t blend(uint32_t a, uint32_t b, float t) {
    uint32_t c = 0;
    for (int shift : {0, 8, 16}) {
        int v = (a >> shift) & 255, w = (b >> shift) & 255;
        c |= uint32_t(v + (w - v) * t) << shift;
    }
    return c;
}
std::string count(int n) {
    if (n < 1000)
        return std::to_string(n);
    char b[24];
    snprintf(b, sizeof(b), n % 1000 ? "%.1fK" : "%.0fK", n / 1000.0);
    return b;
}
std::vector<std::string> wrap(const std::string &text, lgfx::LGFX_Sprite &g, int width) {
    std::vector<std::string> lines;
    std::string line;
    for (size_t i = 0; i < text.size();) {
        size_t end = text.find(' ', i);
        std::string word = text.substr(i, end == std::string::npos ? end : end - i);
        if (!line.empty() && g.textWidth((line + " " + word).c_str()) > width) {
            lines.push_back(line);
            line.clear();
        }
        if (!line.empty())
            line += " ";
        line += word;
        if (end == std::string::npos)
            break;
        i = end + 1;
    }
    if (!line.empty())
        lines.push_back(line);
    return lines;
}
bool same_catalog(const std::vector<Model> &a, const std::vector<Model> &b) {
    if (a.size() != b.size())
        return false;
    for (size_t i = 0; i < a.size(); ++i)
        if (a[i].name != b[i].name || a[i].efforts != b[i].efforts)
            return false;
    return true;
}
} // namespace
Dial::Dial(lgfx::LGFX_Sprite &canvas) : g(canvas) {
    sessions = {
        {"demo:codex",
         "Codex",
         "Parser review",
         "Working",
         "GPT-6.2 Sol",
         "Medium",
         "Review parser changes and confirm invalid input coverage.",
         126000,
         200000,
         true,
         false,
         {{"GPT-6.2 Sol", {"Low", "Medium", "High"}},
          {"GPT-6.2 Astra", {"High", "Max"}},
          {"GPT-6.1 Sol", {"Low", "Medium", "High"}}}},
        {"demo:claude",
         "Claude",
         "CrowPanel driver",
         "Working",
         "Sonnet",
         "High",
         "Compare the touch and encoder reports for the CrowPanel driver.",
         38400,
         160000,
         true,
         false,
         {{"Sonnet", {"Low", "Medium", "High"}}, {"Opus", {"Medium", "High", "Max"}}, {"Haiku", {}}}}};
    for (int i = 0; i < 2; i++) {
        Session copy = sessions[i];
        copy.id += i ? ":permission" : ":question";
        copy.state = "Needs you";
        copy.request_type = i ? "Permission" : "Question";
        copy.title = copy.request_type + " demo";
        sessions.push_back(std::move(copy));
    }
    pin = sessions.front().id;
}
void Dial::restore_pin(const std::string &id) {
    pin = id;
    pinned = true;
    if (current().id != id) {
        Session saved;
        saved.id = id;
        saved.provider = "Session";
        saved.title = "Pinned session";
        saved.state = "Unavailable";
        sessions.push_back(std::move(saved));
    }
}
const Session &Dial::current() const {
    for (const auto &s : sessions)
        if (s.id == pin)
            return s;
    return sessions.front();
}
const char *Dial::page_name() const {
    static const char *names[] = {"home",   "picker", "model",   "effort", "details",
                                  "result", "review", "choices", "confirm"};
    return names[int(page)];
}
void Dial::show(Page p) {
    page = p;
    opened = clock;
    dirty = true;
    if (finger.down)
        finger.cancelled = true;
}
void Dial::home() {
    focus = 0;
    detail = 0;
    show(Page::Home);
}
void Dial::snapshot(std::vector<Session> live, bool follow_desktop) {
    const Session old = current();
    const std::string browsing = page == Page::Picker ? sessions[cursor].id : "";
    if (follow_desktop) {
        if (live.empty()) {
            Session empty;
            empty.id = "desktop:empty";
            empty.title = "Select a session";
            live.push_back(std::move(empty));
        }
        if (live.front().id != desktop_target) {
            desktop_target = live.front().id;
            pin = desktop_target;
            pinned = true;
            sleeping = false;
            waiting = 0;
            pending_id.clear();
            home();
        }
    } else {
        desktop_target.clear();
    }
    for (const auto &s : sessions)
        if (s.demo)
            live.push_back(s);
    if (page == Page::Picker && finger.down &&
        (live.size() != sessions.size() ||
         !std::equal(live.begin(), live.end(), sessions.begin(),
                     [](const Session &a, const Session &b) { return a.id == b.id; })))
        finger.cancelled = true;
    sessions = std::move(live);
    auto locate = [&](const std::string &id) {
        return std::find_if(sessions.begin(), sessions.end(), [&](const Session &s) { return s.id == id; });
    };
    if (!pinned && old.demo && !sessions.front().demo) {
        pin = sessions.front().id;
        pinned = true;
        home();
    }
    if (locate(pin) == sessions.end()) {
        // Retain the exact identity across collector gaps. The picker can select a new one.
        Session gone = old;
        if (old.id != pin) {
            gone = {};
            gone.title = "Pinned session";
            gone.provider = "Session";
        }
        gone.id = pin;
        gone.demo = false;
        gone.state = "Unavailable";
        gone.catalog.clear();
        gone.can_open = false;
        sessions.push_back(std::move(gone));
    }
    if (page == Page::Picker) {
        auto it = locate(browsing);
        cursor = it == sessions.end() ? 0 : int(it - sessions.begin());
    }
    const auto &s = current();
    if (!s.demo && s.state == "Needs you" && (!linked || old.state != s.state || old.id != s.id))
        sleeping = false;
    if ((page == Page::Model || page == Page::Effort) &&
        (old.model != s.model || old.effort != s.effort || !same_catalog(old.catalog, s.catalog)))
        home();
    linked = true;
    dirty = true;
}
void Dial::offline() {
    if (!linked)
        return;
    linked = false;
    if (waiting) {
        waiting = 0;
        result = "Connection lost. Check on Mac";
        show(Page::Result);
    } else if (!current().demo)
        home();
    dirty = true;
}
void Dial::pick() {
    cursor = 0;
    for (size_t i = 0; i < sessions.size(); ++i)
        if (sessions[i].id == pin)
            cursor = i;
    show(Page::Picker);
}
void Dial::edit(bool effort) {
    const auto &s = current();
    if ((!s.demo && !linked) || s.catalog.empty()) {
        detail = 1;
        show(Page::Details);
        return;
    }
    model = 0;
    for (size_t i = 0; i < s.catalog.size(); ++i)
        if (s.catalog[i].name == s.model)
            model = i;
    if (effort)
        enter_effort();
    else
        show(Page::Model);
}
void Dial::enter_effort() {
    const auto &s = current();
    const auto &levels = s.catalog[model].efforts;
    auto it = std::find(levels.begin(), levels.end(), s.effort);
    level = it == levels.end() ? -1 : int(it - levels.begin());
    show(Page::Effort);
}
void Dial::turn(int delta) {
    if (sleeping) {
        sleeping = false;
        dirty = true;
        return;
    }
    const auto &s = current();
    switch (page) {
    case Page::Review:
        review = bounded(review + delta, 2);
        break;
    case Page::Choices:
        choice = bounded(choice + delta, 3);
        break;
    case Page::Confirm:
        show(Page::Choices);
        break;
    case Page::Home:
        focus = bounded(focus + delta, s.can_open && linked ? 5 : 4);
        break;
    case Page::Picker:
        cursor = bounded(cursor + delta, sessions.size());
        break;
    case Page::Model:
        model = bounded(model + delta, s.catalog.size());
        break;
    case Page::Effort:
        if (!s.catalog[model].efforts.empty())
            level = bounded(level + delta, s.catalog[model].efforts.size());
        break;
    case Page::Details:
        detail = bounded(detail + delta, 3);
        break;
    default:
        break;
    }
    dirty = true;
}
void Dial::send(const char *kind) {
    const auto &s = current();
    if (waiting || (!s.demo && !linked))
        return;
    cJSON *o = cJSON_CreateObject();
    cJSON_AddStringToObject(o, "action", kind);
    cJSON_AddStringToObject(o, "id", s.id.c_str());
    cJSON_AddNumberToObject(o, "seq", ++seq);
    if (page == Page::Effort) {
        const auto &m = s.catalog[model];
        const std::string effort = level < 0 ? "" : m.efforts[level];
        if (s.demo) {
            for (auto &v : sessions)
                if (v.id == pin) {
                    v.model = m.name;
                    v.effort = effort;
                    break;
                }
            cJSON_Delete(o);
            result = "Demo settings applied";
            show(Page::Result);
            return;
        }
        cJSON_AddStringToObject(o, "model", m.name.c_str());
        cJSON_AddStringToObject(o, "effort", effort.c_str());
        cJSON_AddStringToObject(o, "expectedModel", s.model.c_str());
        cJSON_AddStringToObject(o, "expectedEffort", s.effort.c_str());
    }
    char *line = cJSON_PrintUnformatted(o);
    dial_emit(line);
    cJSON_free(line);
    cJSON_Delete(o);
    pending_id = pin;
    waiting = seq;
    deadline = 0;
    result = "Sending to Mac";
    show(Page::Result);
}
void Dial::expire(int64_t now) {
    clock = now;
    if (!waiting)
        return;
    if (!deadline)
        deadline = now + 12000;
    if (now > deadline)
        response(waiting, "No confirmation. Check on Mac");
}
void Dial::response(int id, const std::string &msg) {
    if (id != waiting || !waiting)
        return;
    waiting = 0;
    if (pin == pending_id) {
        result = msg;
        show(Page::Result);
    }
}
void Dial::primary() {
    const auto &s = current();
    if (s.demo && !s.request_type.empty()) {
        review = 0;
        choice = 0;
        show(Page::Review);
    } else if (s.state == "Needs you" && s.can_open && linked)
        send("open");
    else {
        detail = s.demo ? 0 : 2;
        show(Page::Details);
    }
}
void Dial::press(int64_t down_at) {
    if (sleeping) {
        sleeping = false;
        dirty = true;
        return;
    }
    const auto &s = current();
    switch (page) {
    case Page::Home:
        if (s.id == "desktop:empty") break;
        if (focus == 0)
            primary();
        else if (focus <= 2)
            edit(focus == 2);
        else if (focus == 3)
            pick();
        else
            send("open");
        break;
    case Page::Picker:
        pin = sessions[cursor].id;
        pinned = true;
        dial_save_pin(pin);
        home();
        break;
    case Page::Model:
        enter_effort();
        break;
    case Page::Effort: {
        const auto &m = s.catalog[model];
        if (level < 0 && !m.efforts.empty())
            break;
        if (m.name == s.model && (level < 0 || m.efforts[level] == s.effort))
            home();
        else
            send("settings");
        break;
    }
    case Page::Review:
        if (!review) {
            review = 1;
            dirty = true;
        } else
            show(Page::Choices);
        break;
    case Page::Choices:
        if (choice)
            show(Page::Confirm);
        else
            home();
        break;
    case Page::Confirm:
        if (s.demo && !s.request_type.empty() && down_at - opened >= 500) {
            for (auto &item : sessions)
                if (item.id == pin) {
                    item.state = "Idle";
                    item.request_type.clear();
                    break;
                }
            result = "Demo response received";
            show(Page::Result);
        }
        break;
    case Page::Details:
        home();
        break;
    case Page::Result:
        if (!waiting)
            home();
        break;
    }
}
void Dial::hold() {
    if (sleeping) {
        sleeping = false;
        dirty = true;
    } else if (page == Page::Home)
        pick();
    else if (!waiting)
        home();
}
void Dial::label(const std::string &text, int x, int y, int width, const lgfx::IFont *font, uint32_t color) {
    g.setFont(font);
    g.setTextSize(1);
    g.setTextDatum(lgfx::textdatum_t::middle_center);
    g.setTextColor(color);
    auto t = text;
    if (g.textWidth(t.c_str()) > width) {
        while (!t.empty() && g.textWidth((t + "...").c_str()) > width) {
            size_t i = t.size() - 1;
            while (i && (uint8_t(t[i]) & 0xc0) == 0x80)
                --i;
            t.resize(i);
        }
        t += "...";
    }
    g.drawString(t.c_str(), x, y);
}
void Dial::pill(const std::string &text, int x, int w, bool selected) {
    g.fillRoundRect(x - w / 2, 276, w, 43, 21, selected ? accent : panel);
    label(text, x, 297, w - 10, body, selected ? uint32_t(0x15181b) : ink);
}
void Dial::ring(int percent, bool alert) {
    for (int i = 0; i <= 52; ++i) {
        const float a = -147 + i * 294.f / 52;
        const bool major = i % 4 == 2;
        uint32_t c = subtle;
        if (alert)
            c = amber;
        else if (percent >= 0 && i < int(std::round(percent * .53f)))
            c = blend(current().provider == "Claude" ? 0xed8c75 : 0xb6f891, accent, i / 52.f);
        g.drawWideLine(ix(a, major ? 148 : 155), iy(a, major ? 148 : 155), ix(a, 168), iy(a, 168),
                       major ? 3 : 2, c);
    }
}
void Dial::glyph(int i, int x, int y, int r, uint32_t color) {
    if (i % 3 == 0) {
        g.drawCircle(x, y, r / 2, color);
        for (int k = 0; k < 12; k++) {
            float a = k * 30 * rad;
            g.drawWideLine(x + r * .72f * cosf(a), y + r * .72f * sinf(a), x + r * cosf(a), y + r * sinf(a),
                           2, color);
        }
    } else {
        int n = i % 3 == 1 ? 8 : 6;
        for (int k = 0; k < n; k++) {
            float a = (k * 360.f / n - 90) * rad, b = ((k + 1) * 360.f / n - 90) * rad;
            int r1 = n == 8 && k % 2 ? r / 3 : r, r2 = n == 8 && (k + 1) % 2 ? r / 3 : r;
            g.drawWideLine(x + r1 * cosf(a), y + r1 * sinf(a), x + r2 * cosf(b), y + r2 * sinf(b), 2, color);
        }
    }
}
void Dial::draw() {
    dirty = false;
    if (sleeping) {
        g.fillScreen(0);
        return;
    }
    const auto &s = page == Page::Picker ? sessions[cursor] : current();
    bool warm = s.provider == "Claude";
    accent = warm ? 0xffbaaa : 0x8df1e3;
    ink = warm ? 0xe5c7bf : 0xbad6dc;
    subtle = warm ? 0x553a43 : 0x304852;
    background = warm ? 0x25191e : 0x071923;
    panel = warm ? 0x462d35 : 0x193542;
    g.fillScreen(background);
    for (int r = 177; r > 0; r -= 5)
        g.fillCircle(180, 172, r, blend(background, panel, .55f * (1 - r / 178.f)));
    const bool offline = !s.demo && !linked;
    const bool alert = !offline && s.state == "Needs you";
    const int percent =
        s.capacity > 0 && s.used >= 0 ? std::clamp(int(std::lround(100. * s.used / s.capacity)), 0, 100) : -1;
    std::string header = (s.demo ? "Demo / " : "") + s.provider + " / " + s.title;
    if (page == Page::Home && s.id == "desktop:empty") {
        ring(-1, false);
        label("TOKEN CAFE", 180, 96, 180, small, accent);
        label("Select a session", 180, 156, 262, title_font, white);
        label("in the desktop app", 180, 193, 232, body, ink);
        label("Hold dial for demos", 180, 255, 196, small, ink);
        return;
    }
    if (page == Page::Home) {
        ring(percent, alert);
        label(header, 180, 66, 202, small, ink);
        label(offline ? "Mac offline" : s.state + " / Context used", 180, 91, 248, body,
              alert ? amber : accent);
        label(alert         ? "Needs you"
              : percent < 0 ? "--"
                            : std::to_string(percent) + "%",
              180, 142, 238, large, alert ? amber : white);
        label(percent < 0 ? "Usage unavailable" : count(s.used) + " / " + count(s.capacity) + " tokens", 180,
              177, 230, small, ink);
        g.fillRoundRect(83, 199, 194, 56, 10, panel);
        if (focus == 1)
            g.fillRoundRect(84, 200, 113, 54, 9, subtle);
        if (focus == 2)
            g.fillRoundRect(199, 200, 77, 54, 9, subtle);
        g.drawRoundRect(83, 199, 194, 56, 10, subtle);
        g.drawFastVLine(198, 200, 54, subtle);
        bool observed = !s.demo && s.catalog.empty();
        label(observed ? "Last model" : "MODEL", 140, 213, 103, small, accent);
        label(observed ? "Last effort" : "EFFORT", 238, 213, 74, small, accent);
        label(s.model.empty() ? "Unknown" : s.model, 140, 237, 109, body, white);
        label(s.effort.empty() ? (s.demo ? "Fixed" : "Unknown") : s.effort, 238, 237, 71, body, white);
        std::string primary = alert && s.demo ? "Review" : alert && s.can_open ? "Open on Mac" : "Details";
        pill(focus == 3   ? "Sessions"
             : focus == 4 ? "Open on Mac"
                          : primary,
             180, 123, focus == 0 || focus >= 3);
    } else if (page == Page::Model) {
        const auto &choices = s.catalog;
        for (int i = 0; i <= 42; i++) {
            float a = -126 + 6 * i;
            g.fillCircle(ix(a, 165), iy(a, 165), 2, subtle);
        }
        g.fillRoundRect(109, 111, 142, 144, 28, panel);
        g.drawRoundRect(109, 111, 142, 144, 28, accent);
        label(s.title, 180, 52, 165, small, ink);
        label("MODEL", 180, 77, 160, body, accent);
        label(std::to_string(model + 1) + " of " + std::to_string(choices.size()), 180, 98, 120, small, ink);
        for (int d = -1; d <= 1; d++) {
            int n = model + d;
            if (n < 0 || n >= int(choices.size()))
                continue;
            int x = 180 + d * 125;
            glyph(n, x, 166, d ? 13 : 28, d ? ink : accent);
            label(choices[n].name, x, d ? 213 : 226, d ? 70 : 136, d ? small : body, d ? ink : white);
        }
        pill("Cancel", 121, 75, false);
        pill("Continue", 226, 102, true);
    } else if (page == Page::Effort) {
        const auto &m = s.catalog[model];
        int n = m.efforts.size();
        auto angle = [&](int i) { return n <= 1 ? 0.f : -126.f + 252.f * i / (n - 1); };
        for (int i = 0; i <= 84; i++) {
            float a = -126 + i * 3;
            uint32_t c = level >= 0 && a <= angle(level) ? blend(warm ? 0xf49b84 : 0x9cf0b6, accent, i / 84.f)
                                                         : subtle;
            g.drawWideLine(ix(a, 164), iy(a, 164), ix(a + 2.9f, 164), iy(a + 2.9f, 164), 8, c);
            if (i % 2 == 0)
                g.drawLine(ix(a, 147), iy(a, 147), ix(a, 152), iy(a, 152), c);
        }
        for (int i = 0; i < n; i++) {
            float a = angle(i);
            g.drawWideLine(ix(a, 143), iy(a, 143), ix(a, i == level ? 171 : 154),
                           iy(a, i == level ? 171 : 154), 3, i == level ? amber : ink);
            if (m.name == s.model && m.efforts[i] == s.effort)
                g.fillCircle(ix(a, 138), iy(a, 138), 4, mint);
            if (n <= 4)
                label(m.efforts[i], ix(a, 114), iy(a, 123), 63, small, i == level ? white : ink);
        }
        label(s.title, 180, 78, 190, small, ink);
        label("EFFORT", 180, 104, 200, body, accent);
        label(m.name, 180, 130, 210, body, ink);
        label(n == 0      ? "Fixed"
              : level < 0 ? "Choose effort"
                          : m.efforts[level],
              180, 180, 214, title_font, white);
        label("Applied / " + (s.effort.empty() ? "Fixed" : s.effort), 180, 219, 192, small, mint);
        bool unchanged = m.name == s.model && (level < 0 ? s.effort.empty() : m.efforts[level] == s.effort);
        pill("Cancel", 121, 75, false);
        pill(unchanged ? "Done" : "Apply", 226, 88, n == 0 || level >= 0);
    } else if (page == Page::Review || page == Page::Choices || page == Page::Confirm) {
        ring(-1, false);
        label(header, 180, 68, 205, small, ink);
        bool permission = s.request_type == "Permission";
        std::string options[3] = {"Back", permission ? "Approve once" : "Encoder direction",
                                  permission ? "Deny" : "Touch release"};
        label(page == Page::Review    ? s.request_type
              : page == Page::Choices ? "Choose response"
                                      : "Confirm response",
              180, 99, 225, body, amber);
        if (page == Page::Review) {
            label(std::to_string(review + 1) + " / 2", 180, 130, 120, small, ink);
            std::string text = permission ? (review ? "pytest tests/encoder"
                                                    : "Run the encoder test for the CrowPanel driver?")
                                          : (review ? "Choose one input for the next bench test."
                                                    : "Which input should the next driver test exercise?");
            g.setFont(body);
            auto lines = wrap(text, g, 224);
            for (size_t i = 0; i < lines.size(); i++)
                label(lines[i], 180, 161 + int(i) * 23, 234, body, white);
            pill("Back", 121, 74, false);
            pill(review ? "Continue" : "Next", 226, 100, true);
        } else if (page == Page::Choices) {
            for (int i = 1; i < 3; i++) {
                int y = 140 + (i - 1) * 56;
                g.fillRoundRect(75, y, 210, 45, 10, choice == i ? accent : panel);
                label(options[i], 180, y + 22, 196, body, choice == i ? uint32_t(0x15181b) : white);
            }
            pill("Back", 180, 82, choice == 0);
        } else {
            label(options[choice], 180, 177, 234, title_font, white);
            pill("Back", 121, 74, false);
            pill("Send", 226, 86, true);
        }
    } else {
        ring(-1, false);
        label(header, 180, 69, 198, small, ink);
        if (page == Page::Picker) {
            label("CHOOSE SESSION", 180, 99, 218, body, accent);
            label(std::to_string(cursor + 1) + " of " + std::to_string(sessions.size()), 180, 129, 180, small,
                  ink);
            label(s.title, 180, 173, 252, title_font, white);
            label(s.id == "desktop:empty" ? "Token Cafe" : s.id.substr(s.id.size() > 12 ? s.id.size() - 12 : 0), 180, 210, 190, small, ink);
            label(s.demo ? "Local demo" : s.state, 180, 235, 200, small, accent);
            pill("Back", 121, 74, false);
            pill("Pin", 226, 80, true);
        } else {
            label(page == Page::Result ? "SESSION"
                  : detail == 0        ? "TASK"
                  : detail == 1        ? "SETTINGS"
                                       : "CONTEXT",
                  180, 100, 190, body, accent);
            const auto text = page == Page::Result ? result
                              : detail == 0        ? s.task
                              : detail == 1        ? (s.model.empty() ? "Model unknown" : s.model) + " / " +
                                                  (s.effort.empty() ? "effort unknown" : s.effort) +
                                                  (s.catalog.empty() ? " (last observed; change on Mac)" : "")
                              : percent < 0 ? "The session has not reported a context window."
                                            : std::to_string(s.used) + " of " + std::to_string(s.capacity) +
                                                  " tokens used.";
            g.setFont(body);
            auto lines = wrap(text.empty() ? "No task reported" : text, g, 220);
            int n = std::min(int(lines.size()), 5);
            for (int i = 0; i < n; i++)
                label(i == 4 && lines.size() > 5 ? lines[i] + "..." : lines[i], 180,
                      179 + (2 * i - n + 1) * 11, 222, body, white);
            if (page == Page::Details)
                label(std::to_string(detail + 1) + " / 3", 180, 252, 100, small, ink);
            if (!waiting)
                pill("Back", 180, 85, true);
        }
    }
}
int Dial::target(int x, int y) const {
    if (y >= 274 && y <= 322) {
        if (page == Page::Choices)
            return abs(x - 180) < 43 ? 2 : 0;
        if (page == Page::Home || page == Page::Details || page == Page::Result)
            return abs(x - 180) < 68 ? 1 : 0;
        if (abs(x - 121) < 40)
            return 2;
        if (abs(x - 226) < 53)
            return 1;
    }
    if (page == Page::Home) {
        if (x >= 83 && x <= 277 && y >= 199 && y <= 255)
            return x < 198 ? 3 : 4;
        if (y >= 54 && y <= 77 && abs(x - 180) < 99)
            return 5;
        if (std::hypot(x - 180, y - 138) <= 54)
            return 6;
    }
    if (page == Page::Model && y > 126 && y < 240) {
        if (abs(x - 180) < 65)
            return 6;
        if (x < 86)
            return 7;
        if (x > 274)
            return 8;
    }
    if (page == Page::Choices && x >= 75 && x <= 285) {
        if (y >= 140 && y <= 185)
            return 11;
        if (y >= 196 && y <= 241)
            return 12;
    }
    if (page == Page::Picker && std::hypot(x - 180, y - 180) <= 65)
        return 6;
    return 0;
}
void Dial::touch(bool down, int x, int y, int64_t at) {
    if (!finger.down && !down)
        return;
    float r = std::hypot(x - 180, y - 180), a = bearing(x, y);
    if (!finger.down) {
        finger = {};
        touch_start = at;
        finger.down = true;
        finger.x = x;
        finger.y = y;
        finger.angle = a;
        finger.start_page = page;
        finger.old_focus = focus;
        finger.old_cursor = page == Page::Model ? model : page == Page::Details ? detail : cursor;
        if (page == Page::Review || page == Page::Choices)
            finger.old_cursor = page == Page::Review ? review : choice;
        finger.old_level = level;
        if (sleeping) {
            sleeping = false;
            dirty = true;
            finger.cancelled = true;
            return;
        }
        if (page == Page::Home && current().id == "desktop:empty") {
            finger.cancelled = true;
            return;
        }
        finger.target = target(x, y);
        if (!finger.target && page == Page::Effort && r >= 124 && r <= 180 && fabsf(a) <= 126)
            finger.target = 10;
        if (!finger.target && page != Page::Effort && r >= 130 && r <= 180)
            finger.target = 9;
    }
    if (down && !finger.cancelled) {
        finger.moved |= std::hypot(x - finger.x, y - finger.y) > 8;
        if ((finger.target == 9 || finger.target == 10) &&
            (r > 180 || r < (finger.target == 10 ? 124 : 116) || (finger.target == 10 && fabsf(a) > 126))) {
            focus = finger.old_focus;
            level = finger.old_level;
            if (page == Page::Model)
                model = finger.old_cursor;
            else if (page == Page::Details)
                detail = finger.old_cursor;
            else if (page == Page::Review)
                review = finger.old_cursor;
            else if (page == Page::Choices)
                choice = finger.old_cursor;
            else if (page == Page::Picker)
                cursor = bounded(finger.old_cursor, sessions.size());
            finger.cancelled = true;
            dirty = true;
            return;
        }
        if (finger.target == 9) {
            finger.travel += std::remainder(a - finger.angle, 360.f);
            finger.angle = a;
            while (fabsf(finger.travel) >= 30) {
                int d = finger.travel > 0 ? 1 : -1;
                turn(d);
                finger.travel -= 30 * d;
            }
        } else if (finger.target == 10) {
            int n = current().catalog[model].efforts.size();
            if (n) {
                int next = std::lround((a + 126) * (n - 1) / 252.f);
                if (next != level) {
                    level = next;
                    dirty = true;
                }
            }
        }
        return;
    }
    if (!down) {
        finger.down = false;
        if (finger.cancelled || finger.start_page != page || (finger.target == 9 || finger.target == 10))
            return;
        if (finger.moved) {
            int delta = page == Page::Model ? x - finger.x : y - finger.y;
            if (abs(delta) > 25 && (page == Page::Model || page == Page::Effort || page == Page::Details ||
                                    page == Page::Picker))
                turn(delta < 0 ? 1 : -1);
            return;
        }
        if (finger.target != target(x, y))
            return;
        switch (finger.target) {
        case 1:
            if (page == Page::Home && focus < 3)
                focus = 0;
            press(touch_start);
            break;
        case 2:
            if (page == Page::Confirm)
                show(Page::Choices);
            else
                home();
            break;
        case 3:
            edit(false);
            break;
        case 4:
            edit(true);
            break;
        case 5:
            pick();
            break;
        case 6:
            press();
            break;
        case 7:
            turn(-1);
            break;
        case 8:
            turn(1);
            break;
        case 11:
        case 12:
            choice = finger.target - 10;
            show(Page::Confirm);
            break;
        }
    }
}
