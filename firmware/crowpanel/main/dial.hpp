#pragma once
#include <LovyanGFX.hpp>
#include <cstdint>
#include <string>
#include <vector>

struct Model {
    std::string name;
    std::vector<std::string> efforts;
};
struct Session {
    std::string id, provider, title, state, model, effort, task;
    int used = -1, capacity = 0;
    bool demo = false, can_open = false;
    std::vector<Model> catalog;
    std::string request_type{};
};
enum class Page { Home, Picker, Model, Effort, Details, Result, Review, Choices, Confirm };
class Dial {
  public:
    explicit Dial(lgfx::LGFX_Sprite &canvas);
    void snapshot(std::vector<Session> live, bool follow_desktop = false);
    void offline();
    void restore_pin(const std::string &id);
    void turn(int delta);
    void press(int64_t down_at = 0);
    void hold();
    void touch(bool down, int x, int y, int64_t at = 0);
    void draw();
    void expire(int64_t now);
    void response(int seq, const std::string &message);
    const Session &current() const;
    const char *page_name() const;
    std::string pin;
    bool dirty = true, linked = false, sleeping = false;

  private:
    lgfx::LGFX_Sprite &g;
    std::vector<Session> sessions;
    Page page = Page::Home;
    int focus = 0, cursor = 0, model = 0, level = -1, detail = 0, seq = 0, waiting = 0;
    bool pinned = false;
    std::string desktop_target;
    std::string result, pending_id;
    int64_t deadline = 0, clock = 0, opened = 0, touch_start = 0;
    int review = 0, choice = 0;
    void primary();
    struct Gesture {
        bool down = false, moved = false, cancelled = false;
        int x = 0, y = 0, target = 0, old_focus = 0, old_cursor = 0, old_level = 0;
        float angle = 0, travel = 0;
        Page start_page = Page::Home;
    } finger;
    void home();
    void show(Page p);
    void edit(bool effort);
    void pick();
    void send(const char *kind);
    void enter_effort();
    void ring(int percent, bool alert);
    void label(const std::string &text, int x, int y, int max_width, const lgfx::IFont *font, uint32_t color);
    void pill(const std::string &text, int x, int width, bool selected);
    void glyph(int index, int x, int y, int size, uint32_t color);
    int target(int x, int y) const;
    uint32_t accent = 0, background = 0, subtle = 0, ink = 0, panel = 0;
};
void dial_emit(const std::string &line);
void dial_save_pin(const std::string &id);
