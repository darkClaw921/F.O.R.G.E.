# tmux::tests::list_sessions_success_still_parses_sessions

Проверяет успешный Output list-sessions: строка work|$0|1|2|1700000000|/tmp/work| дает одну SessionInfo с именем work и двумя окнами. Защищает существующий успешный путь при выделении parse_list_sessions_output; данные синтетические, tmux не запускается.
