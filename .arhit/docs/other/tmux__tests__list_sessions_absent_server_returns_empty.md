# tmux::tests::list_sessions_absent_server_returns_empty

Регрессионная проверка результата list-sessions со статусом 1: сообщения no server running и error connecting to ... (No such file or directory) для macOS /private/tmp/tmux-501/default и Linux /tmp/tmux-1000/default дают пустой успешный список. Использует session_output и parse_list_sessions_output, не затрагивает пользовательские tmux-сессии или PATH. Обеспечивает корректную работу API до первой tmux-сессии.
