# tmux::tests::session_output

Тестовый конструктор std::process::Output из числового exit-кода, stdout и stderr. На Unix использует ExitStatusExt::from_raw(code << 8) для корректного статуса процесса. Применяется только в модуле tests для регрессий list_sessions, не меняет окружение и не затрагивает tmux-сервер.
