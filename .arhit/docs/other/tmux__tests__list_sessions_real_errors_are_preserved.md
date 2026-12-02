# tmux::tests::list_sessions_real_errors_are_preserved

Проверяет, что неуспешный list-sessions с Permission denied, Connection refused, отсутствующим конфигурационным файлом и unknown command возвращает Err с исходным stderr и кодом выхода Some(1). Защищает от чрезмерно широкой обработки строки No such file or directory как пустого списка. Изолирован через синтетический Output и не запускает tmux.
