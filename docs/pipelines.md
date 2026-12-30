# Pipelines

A pipeline folder does the work of a project without the app. It has the program `datasmith`, the recipe and the settings. A schedule, a script or another program starts it. This page says what the folder does and what it cannot do. Each claim has the name of the test that shows it. A claim without a name is a limit or a decision.

The program uses the same code as the app for every step. There is no second implementation. (`the_program_gives_the_same_database_for_steps_of_every_kind`, `the_program_gives_the_same_related_tables`, `the_program_gives_the_same_protected_copy_with_the_key_of_the_app`, `the_program_gives_the_same_tables_on_a_server`)

## The folder

The screen Run makes the folder with "Run without the app". The folder can go to another computer with the same system.

| File                    | What it is                                                                        |
| ----------------------- | --------------------------------------------------------------------------------- |
| `datasmith`             | The program. On Windows it is `datasmith.exe`.                                    |
| `recipe.datasmith.json` | The steps of the project. It has no SQL, no script and no password.               |
| `settings.toml`         | The places of this computer: files, database, copies, passwords and keys.         |
| `run.sh`, `run.cmd`     | Start a run and give its exit code.                                               |
| `README.html`           | The same instructions for the person who has the folder. `LEEME.html` in Spanish. |
| `schedule/`             | Files for the scheduler of the system, ready to install by hand.                  |
| `Containerfile`         | An image with only the program, on Linux.                                         |
| `state/`                | What the runs learned, the open question, the answers and the records.            |

- A folder gives the project back with the places of its settings. A path in the settings starts at the folder, unless it starts at the root. (`an_exported_folder_gives_the_project_back_with_the_places_of_its_settings`, `a_path_of_the_settings_starts_at_the_folder_unless_it_starts_at_the_root`)
- A mistake in the settings says its line. A missing place says which thing has no place. (`settings_with_a_mistake_say_the_line_and_a_missing_place_says_the_thing`)
- A name from the project never writes a setting. (`a_name_never_writes_a_setting`)
- The export never writes into a folder that is something else, and all its files stay inside the folder. (`an_export_never_takes_the_folder_of_another_thing`, `the_other_files_of_an_export_stay_inside_the_folder`)
- Only the user of the computer can read the state. (`only_the_user_reads_the_state`)
- The page of the folder needs nothing from a network and runs nothing. A name that a person wrote is only text in it. (`the_page_needs_nothing_from_a_network_and_runs_nothing`, `a_name_of_a_person_is_only_text_in_the_page`)

## Commands

| Command                | What it does                                                                                  |
| ---------------------- | --------------------------------------------------------------------------------------------- |
| `datasmith check`      | Reads the files and says what a run would do. Changes nothing.                                |
| `datasmith run`        | Reads the files and saves the database and the protected copies.                              |
| `datasmith answer`     | Shows the open question. With a word, it answers it.                                          |
| `datasmith watch`      | Waits, and starts a run when a new file is complete.                                          |
| `datasmith serve`      | Starts the local API.                                                                         |
| `datasmith token read` | Makes a token that can read. `run` makes one that also starts runs, and `remove` removes all. |

`--folder` names another folder than the present one. `--json` gives the result for another program. `--notify` shows a notification when a run needs a person. A password or a key is never a word of a command. (`a_command_can_have_its_options_before_or_after_it`, `words_that_are_no_call_say_why`)

| Code | What it means                                                                                     |
| ---- | ------------------------------------------------------------------------------------------------- |
| 0    | The run saved, or nothing was new.                                                                |
| 1    | Something failed: a disk, a server, a mistake in the settings, or another run on the same folder. |
| 2    | A person must decide or correct something.                                                        |
| 3    | A rule stopped the run.                                                                           |

(`a_check_changes_nothing_and_a_run_saves_the_tables`, `a_folder_that_is_no_pipeline_and_wrong_words_end_with_code_1`, `settings_without_the_place_of_the_file_end_with_code_2`, `a_file_that_breaks_a_rule_of_the_database_stops_with_code_3`, `the_start_files_give_the_exit_code_of_the_run`)

## A run

- A run reads the files again. The database is the first part, and each protected copy is one more part. A part changes only when all its checks passed. (`a_new_row_of_the_file_is_saved_by_the_next_run`, `the_program_updates_and_adds_the_same_rows_as_the_app`)
- The part that stopped did not change. A part before it that says "saved" is saved. For example, the database can be new while a rule stopped a protected copy.
- When the new files have many more people who are alone in their group than the person accepted, the copy is refused with code 3, and the copy of the last good run stays. (`a_month_with_many_more_people_alone_stops_with_code_3_and_the_old_copy_stays`)
- `pnpm run scenario` ends a run by force at ten moments, on SQLite and on Postgres. The database is the old or the new state each time, and the next run ends well. It also moves the folder, gives the program an empty home and no network, and a new file is saved.
- Only one command works on a folder at the same time. The second one ends with code 1. (`only_one_command_works_on_a_folder_at_the_same_time`, `only_one_run_has_the_folder`)
- A stop ends the run with code 1 and leaves the old state. (`a_stop_ends_with_code_1_and_leaves_no_database`)
- The folder keeps what the last saved run learned about the files, for example the usual number of rows. (`what_the_last_saved_run_learned_stays`)
- The program does not create the folder of a database. (`a_database_for_a_folder_that_is_not_there_stops_with_code_2_and_makes_no_folder`)

## When a file changed

A run that needs a person writes the question in `state/question.json`, stops with code 2 and changes nothing.

- A question has names and counts, and never a value of the data. (`a_question_tells_names_and_counts_and_never_a_value`, `a_name_of_a_file_cannot_change_the_terminal`)
- A column with another name is a question. The answer `yes` changes the recipe of the folder, and the same file loads. (`a_column_with_another_name_is_asked_and_yes_changes_the_recipe_of_the_folder`)
- A file with far fewer rows than usual is a question. (`a_file_with_far_fewer_rows_stops_with_code_2_and_its_answer_lets_the_run_save`)
- A file that is gone stops the run, and the database stays. (`a_file_that_is_gone_stops_with_code_2_and_the_database_stays`)
- A question about a file of a folder names the file, and the run can go on without it. (`a_question_about_a_file_of_a_folder_names_the_file_and_can_go_on_without_it`)
- An answer is one of four words: `accept`, `without`, `yes` or `no`. (`an_answer_is_one_of_four_words`)
- An answer counts only for the question that it answered. An answer that no run needed is forgotten when a run ends well. (`an_answer_for_a_question_that_changed_is_not_used`, `an_answer_that_no_run_needed_is_forgotten_when_a_run_ends_well`)
- An answer can name the question that the person read, with `--question` and the mark that `--json` shows. When the folder has another question at that moment, the answer is not used. The app always sends the mark. (`a_file_with_far_fewer_rows_stops_with_code_2_and_its_answer_lets_the_run_save`, `an_answer_of_the_folder_comes_into_the_project_with_the_next_export`)
- Some questions have no list of answers. Then the person opens the project in the app, decides there and makes the folder again. (`a_file_without_a_needed_column_stops_with_code_2_and_only_the_app_can_answer`)

The app and its folder:

- A new export keeps the settings, the state, the runs and the answers, and adds what is new. (`a_new_export_keeps_the_settings_and_the_state_and_adds_what_is_new`, `an_answer_in_the_folder_is_not_lost_by_a_new_export`, `a_new_export_keeps_the_settings_the_runs_and_the_answers`)
- An answer that changed the recipe of the folder comes into the project with the next export. (`an_answer_of_the_folder_comes_into_the_project_with_the_next_export`)
- When the folder and the project both changed, the person chooses which one stays. (`a_person_chooses_when_the_folder_and_the_project_both_changed`)
- The screen Run shows the runs of the folder. (`the_folder_shows_the_runs_that_happened_without_the_app`)
- The app learns from the runs of its folder only when both save in the same place. (`the_app_learns_from_the_runs_of_its_folder_when_both_save_in_the_same_place`)

## Passwords and keys

- The settings name a file or a variable of the environment for each password and key. The folder does not have them until a person writes them. (`a_password_comes_from_its_file_or_from_the_environment`, `the_key_of_a_copy_only_goes_into_the_folder_when_a_person_asks`)
- The program refuses a file with a secret that other users can read. This check does not exist on Windows. (`a_secret_that_other_users_can_read_is_refused`)
- A copy is made only with the key of its export, so the codes of a new copy fit the old ones. (`a_key_that_is_not_the_one_of_the_export_is_refused`, `a_run_with_a_copy_changes_nothing_until_the_key_of_the_app_is_there`)
- Who has the folder with its secrets can read the database and can find the people of a protected copy again. Send a folder to another person without the folder `secrets`.

## Schedule

The screen Run installs a schedule for the user of the computer. It needs no administrator. On Linux it is a timer of systemd for the user. On Windows it is a task of the Task Scheduler.

- The app installs, shows, changes and removes the schedule completely. (`a_schedule_is_installed_shown_changed_and_removed_completely`, `the_system_installs_starts_and_removes_a_schedule_completely`, `the_system_installs_finds_and_removes_a_task`)
- A run that the computer missed starts later. (`the_timer_says_when_and_starts_a_missed_run_later`, `the_task_of_windows_starts_a_missed_run_later_and_keeps_the_signs_of_a_path`)
- A schedule that somebody removed outside of the app shows as lost. A computer without a scheduler says so. (`a_schedule_that_somebody_removed_outside_of_the_app_shows_as_lost`, `a_computer_without_a_scheduler_says_so_and_the_project_stays_as_it_was`)
- A folder with a path that a file of the system cannot name gets no schedule. (`a_path_that_a_file_of_the_system_cannot_name_is_refused`, `a_folder_that_a_file_of_the_system_cannot_name_gets_no_schedule`)
- A deleted project leaves no schedule. (`a_deleted_project_leaves_no_schedule_and_a_copy_of_a_project_has_none`)
- The page of the folder says how to install the same schedule by hand, also with cron. (`the_page_says_how_to_install_and_remove_the_schedule_of_its_system`, `the_line_of_cron_counts_the_week_from_sunday_and_keeps_the_signs_of_a_path`)

"When a new file arrives" is a watch: a service that stays and starts a run when a file is complete.

- A file that still grows, or that another program holds, starts no run. (`a_file_that_still_grows_starts_no_run_and_a_complete_file_starts_one`, `a_file_that_another_program_holds_is_not_complete`)
- The watch never changes the files of the person. (`a_watch_runs_when_a_file_is_complete_and_never_changes_the_files_of_the_person`)
- A run that fails, for example because a server does not answer, is tried again with the same files. Each try waits two times longer than the one before, at most 15 minutes. With `--notify`, the third failure in a row shows a notification. (`a_watch_tries_a_failed_run_again_with_the_same_files`, `a_run_that_fails_is_tried_again_each_time_later_and_not_more_than_a_limit`)
- An open question stops the watch from running again until the person answers. (`a_question_stops_a_watch_from_running_again_until_the_person_answers`)
- The files that a spreadsheet program writes beside an open file change nothing. (`the_files_that_a_spreadsheet_program_writes_beside_an_open_file_change_nothing`)

A scheduled run shows a notification when it needs a person. The title is the name of the project. The text never has a value of the data. (`a_run_that_needs_a_person_shows_a_notification_without_values_when_it_is_asked_to`, `a_title_is_short_and_has_no_sign_that_changes_a_screen`)

## Local API

`datasmith serve` answers requests of other programs on the same computer, at `127.0.0.1:8737`. It reads the database, and it can start a run. It never writes rows from a request.

| Address                     | What it gives                                          |
| --------------------------- | ------------------------------------------------------ |
| `GET /tables`               | The tables and their columns.                          |
| `GET /tables/{table}`       | Rows in pages, with conditions and an order.           |
| `GET /tables/{table}/{key}` | One row.                                               |
| `POST /runs`                | Starts a run, also with a file that the program sends. |
| `GET /runs/{id}`            | How that run ended.                                    |
| `GET /openapi.json`         | The description of the API.                            |

- Every request needs a token of the folder. The server does not start without one. (`a_request_without_a_token_of_the_folder_gets_nothing`, `the_server_does_not_start_without_a_token`)
- A token is visible one time. The folder keeps only a mark of it (SHA-256), so a copy of the folder gives no token. (`a_token_is_shown_one_time_and_all_tokens_can_be_removed`, `a_token_of_the_app_is_shown_one_time_and_the_folder_keeps_only_its_mark`)
- A token that only reads cannot start a run. (`a_token_that_only_reads_cannot_start_a_run`)
- A web page cannot use the API. A request with another host name or with an origin is refused, and the API sends no CORS header. (`a_request_that_names_another_host_is_refused`, `a_web_page_of_another_origin_is_refused`)
- A name of a table or a column that does not exist is refused, and the answer does not repeat it. A condition is only a value, never SQL. (`a_table_or_a_column_that_does_not_exist_is_refused_without_its_name`, `a_filter_with_sql_inside_is_only_a_value`)
- Pages have a limit. (`a_page_that_is_too_large_or_too_far_is_refused`)
- A file that a program sends has a size limit and a name that is only a name. (`a_sent_file_over_the_limit_is_refused_and_nothing_stays`, `a_sent_file_needs_a_name_that_is_only_a_name`)
- The description has exactly the addresses of the API. (`the_description_has_exactly_the_addresses_of_the_api`)

The part `[api]` of `settings.toml` says what is served (`serves`), the port, and the largest file. When the project has a protected copy, `serves` must name the original or the copy, so the two cannot be confused. (`the_settings_of_the_api_are_read_and_a_word_that_is_not_known_is_a_mistake`, `the_server_does_not_start_when_the_settings_name_something_that_is_not_there`)

The screen Run shows the address, the command and an example, and it makes and removes tokens. It does not start the server. (`the_settings_of_the_folder_say_the_address_and_a_mistake_in_them_is_a_sentence`)

## Container

On Linux the folder has a `Containerfile`. The image has only the program and its libraries. It has no shell, and its user is not root. (`the_container_has_only_the_program_and_a_user_that_is_not_root`)

The build of the image needs a network one time, for the base image. The base image is named by its digest.

## Limits

- `datasmith check` does not find the questions that only the writing finds, for example rows that somebody changed in the database by hand.
- The questions of the program are shorter than the ones of the app, and they have no examples, because they never have a value.
- A protected copy that a rule refuses (code 3) comes after the database of the same run, so the database is already new.
- A pipeline folder is a program with its settings. `settings.toml` can name any server, any file with a password and any variable of the environment. Run only a folder that you made, or that comes from a person you trust. A recipe alone is safe to open, a pipeline folder is not.
- When a protected copy has the name `original`, `serves = "original"` serves that copy and not the full database.
- Everybody with a token reads everything that the API serves. The API has no limit of time for a slow request, so do not open it to a network that you do not trust.
- The identifiers of the runs of the API are lost when the server starts again.
- User timers on Linux need a user who is logged in, or `loginctl enable-linger`. Cron does not start a missed run.
- A source on a server is not watched. Only files are.
- On Windows a console window can appear for a moment at each scheduled run.
- The container is for Linux on x86-64. Inside a container, `localhost` is not the computer.
