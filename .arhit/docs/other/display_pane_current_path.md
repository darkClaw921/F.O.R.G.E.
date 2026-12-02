# display_pane_current_path

Общий резолвер cwd для session_cwd, window_cwd и pane_cwd. Выполняет tmux -u display-message -p -t <target> -F #{pane_current_path}. Параметр target задаёт сессию, окно или панель. Флаг -u сохраняет Unicode в cwd даже при запуске из GUI с не-UTF-8 locale. Ошибки tmux и пустой cwd возвращаются вызывающему коду. Предпросмотр артефакта использует session_cwd, чтобы открыть отчёт относительно активной панели.
