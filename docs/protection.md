# Protected copies

A protected copy is a second database, made from the same clean tables, for somebody who must not know who the people are. This page says what the app does, what it measures and what it cannot know. Each claim has the name of the test that shows it. A claim without a test does not belong here, and `pnpm run check:rules` fails when a named test does not exist.

The app never calls a copy anonymous, and it never says that a copy follows a law. It says what remains, with numbers. The person decides.

## What the app does before the first copy

- **It asks who receives the copy**: the same team, another organization, or everybody. The size of the groups starts at 5, 5 and 20 people. These numbers are ours, not from a law. The person can change them.
- **It guesses who each table is about.** A table can have the column that says who the person is, or it can reach the person through a relation. A code alone is not enough, because products also have codes. Then the app asks. (`a_list_of_products_is_not_taken_for_people`, `the_guesses_name_the_people_and_the_calculated_column`, `the_number_of_a_visit_is_not_taken_for_the_person`)
- **It guesses what each column is**, from its name in English or Spanish, the shape and the check digits of its values, and how different they are. (`names_say_what_a_column_is_in_two_languages`, `check_digits_say_which_number_it_is`, `the_shape_of_the_values_is_stronger_than_the_name`)
- **Only confirmed columns can leave.** A new column, or one that nobody confirmed, is not in the copy. (`a_column_that_nobody_confirmed_is_not_in_the_copy`)

| Class               | Examples                                     | What the app proposes                                                                                                                        |
| ------------------- | -------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| Identifies a person | Name, email, phone, CURP, RFC, internal code | A secret code for the whole value                                                                                                            |
| Describes a person  | Date of birth, city, job                     | A date that each person has one time keeps only its year. Dates of events move. The rest stays, and the search below can make it less exact. |
| Sensitive           | Health, religion, salary                     | The same as a description, and the app checks the groups                                                                                     |
| Free text           | Notes, comments, names of files              | Not in the copy                                                                                                                              |
| Not about a person  | Product, price                               | Stays                                                                                                                                        |

(`an_identifier_is_replaced_as_a_whole_and_a_free_text_leaves`, `the_date_of_a_person_keeps_its_year_and_the_dates_of_events_move`)

The app does not promise to find names inside a text. That is why free text does not leave by default. When it sees an email, a phone or a similar identifier inside a text, it says so. (`a_text_with_an_identifier_inside_is_free_text`)

## What each method does

| Method                    | What it does                                                                                                                                                                                                                                                                                                 | What it does not do                                                                                                                                                |
| ------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Not in the copy           | Nothing of the column leaves.                                                                                                                                                                                                                                                                                |                                                                                                                                                                    |
| Secret code               | The code is the first 80 bits of HMAC-SHA-256 with the key of the copy, over the kind of identifier and the value. Two ways to write the same phone or email give the same code, so tables still fit together. (`the_calculation_is_hmac_with_sha_256`, `all_writings_of_an_identifier_have_the_same_token`) | Who has the key can test names one by one.                                                                                                                         |
| Invented value            | The same key chooses a value from our own lists. Emails and phones cannot reach anybody. (`an_email_and_a_phone_can_not_reach_anybody`, `an_invented_value_is_never_the_original`)                                                                                                                           | Two people can get the same name.                                                                                                                                  |
| Less exact                | A date becomes the first day of its month, quarter, year, 5 years or 10 years. A number becomes the lowest number of its group. A code keeps its first letters. A text that few people have becomes "other". (`a_period_is_its_first_day_and_the_type_stays`, `a_number_becomes_the_start_of_its_group`)     | It loses detail.                                                                                                                                                   |
| Moved dates               | Each person has another secret number of days, the same for all their dates. (`all_dates_of_a_person_move_by_the_same_days_and_people_by_others`)                                                                                                                                                            | The days between two dates of a person stay, and somebody who knows them can use them. The measurement counts this. (`moved_days_still_say_the_days_between_them`) |
| Changed amounts           | Each person has another secret factor. Calculated columns are calculated again, so a total is still exact. (`each_person_has_another_offset_and_factor`, `a_calculated_column_is_true_again_in_the_copy`)                                                                                                    | The proportions between the amounts of a person stay.                                                                                                              |
| Exchanged in small groups | People who look alike get the value of each other.                                                                                                                                                                                                                                                           | The relation with the other columns is weaker.                                                                                                                     |

The app never uses a plain hash, because phones and national identifiers can be tried one by one. It never uses one offset for a complete column, because one known date reveals all the others, and it stops a copy where this happens. (`one_offset_or_factor_for_everybody_is_a_pattern`)

## Keys

- Each copy has its own random key. Two copies with different keys share no code. Two copies with the same key have the same codes, and the report says how many there are. (`two_keys_share_no_token_and_one_key_gives_the_same_ones`, `copies_match_only_with_the_same_key`)
- The key is in one file that only the user of the computer can open. It is not in the recipe, the working data, the copy or a message. (`only_this_user_can_open_a_key`, `a_key_is_never_in_the_working_data_or_in_a_file_of_the_copy`, `a_key_is_never_in_a_message`)
- A person can choose a key that is never saved.
- A project that comes from another computer has no key. The app says so and offers a new one. The codes then do not match the ones of earlier copies. (`a_copy_without_its_key_says_so_and_gets_a_new_one`)
- Removing a copy from a project does not delete its key, because the step can be undone.
- Deleting a key does not make the data anonymous. The original still exists.

## What the app measures

Everything is measured for each person, not for each row. A person with ten equal rows is still alone. (`a_person_with_many_rows_is_alone_all_the_same`)

| Question                                  | How                                                                                                                                                              | Tests                                                                                          |
| ----------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------- |
| Is somebody alone?                        | How many people have a combination of descriptions that nobody else has, or that fewer people have than the chosen group. A missing value is also a description. | `a_missing_description_is_a_description_too`                                                   |
| Do a few known events find a person?      | For each person, the app takes one, two and three of their events, and counts the people who fit.                                                                | `a_few_known_events_find_a_person`                                                             |
| Does the group say the secret?            | How many people are in a group where everybody has the same sensitive value.                                                                                     | `a_group_with_one_secret_says_it_about_everybody`                                              |
| Does an identifier remain?                | The app searches 8 characters in a row of each original identifier, or the complete value when it is shorter, in all columns that leave.                         | `a_part_of_an_identifier_is_a_leftover`, `an_identifier_in_a_table_about_nobody_is_a_leftover` |
| Can the original be joined with the copy? | The app tries it with the columns that remain, and counts the people that it finds.                                                                              | `an_attack_with_the_original_counts_people`                                                    |
| Is one offset or factor enough?           | The most common one must not explain more than half of the rows.                                                                                                 | `one_offset_or_factor_for_everybody_is_a_pattern`                                              |
| Does another column say when?             | A column that stays, such as the name of a monthly file or a number that grows with each sale, must not reveal a moved date.                                     | `a_column_that_says_when_a_moved_date_was_is_found`                                            |

These questions are close to the three of the European guidelines: can somebody be isolated, can two records be linked, and can something be concluded about a person.

### What stops a copy

The app does not write the copy when an identifier remains, when one offset explains a column, when another column reveals a moved date, when nobody said who a table is about, or when the copy would break a rule or a relation of the project. (`an_identifier_inside_a_note_stops_the_copy`, `a_table_without_an_answer_about_its_people_stops_the_copy`, `a_column_that_says_when_a_moved_date_was_is_not_in_a_copy`, `a_changed_value_keeps_the_rules_of_the_project_or_stops_the_copy`)

For the other results the person decides. What they accept is the limit of the next copy. When the files change and the result is worse, the app does not write the new copy, and the old one stays. (`an_accepted_result_is_the_limit_of_the_next_copy`, `a_worse_copy_does_not_replace_the_old_one`)

### The search for the smallest loss

"Improve" makes the descriptions less exact in steps, and looks for the combination with the smallest loss where every group has the chosen size. It says the price in words, for example "You can no longer compare by month". It can also offer to leave out at most 2% of the people. (`the_offer_has_the_smallest_loss_of_all_points_that_reach_the_group_size`, `the_people_of_small_groups_leave_with_all_their_rows_and_what_refers_to_them`)

The method follows the idea of a search in a lattice of generalizations, with records of small groups left out: El Emam K, Dankar FK, Issa R, and others. A globally optimal k-anonymity method for the de-identification of health data. J Am Med Inform Assoc 2009;16(5):670-682. The code, the loss and the limits are our own.

## What is written

- The rows have their own order, and the numbers that the app generated are new. (`the_rows_of_a_copy_have_their_own_order`)
- The copy is always a complete new file or a complete new set of tables, so nothing of an older version stays in it.
- Its dictionary says the tables, types, relations and what happened to each column. It has no examples, no names of files and no origin. (`a_dictionary_of_a_copy_says_what_happened_and_not_where_it_comes_from`, `a_protected_copy_says_what_happened_and_nothing_of_its_origin`)
- Its report says what remains, with the settings and the limits, and has no value. (`a_report_of_a_copy_says_what_remains_and_has_no_value`)
- A copy never takes the place of the original, of a source file or of another copy. (`a_copy_never_takes_the_place_of_the_original_or_of_another_copy`)
- Tests plant values in the originals and search for them in every file of the copy, for SQLite, Postgres, Excel, Parquet and CSV. (`a_copy_in_sqlite_has_valid_relations_and_nothing_of_the_original`, `a_copy_in_a_server_has_valid_relations_and_nothing_of_the_original`, `a_copy_in_a_workbook_is_written_again_with_its_report`, `a_copy_in_parquet_has_nothing_of_the_original`, `a_copy_in_text_files_has_nothing_of_the_original`)

## What the app cannot know

- **What the receiver already knows.** A colleague of a person can recognize them by something that no measurement expects.
- **Other files.** Two copies, or a copy and a public list, can say more together than each one alone.
- **A column that the person classified wrong.** A column that says "not about a person" is not counted as a description or as an event. An exact amount or a rare product can still point to somebody.
- **Meaning.** The app does not understand that two values say the same thing in other words.
- **Order inside texts.** The search for a column that reveals a moved date only looks at the same table, and only compares numbers, dates and values that several people share. A text such as `V-00123` that grows with the time is not found.
- **Groups are not enough.** Large groups do not protect against everything. Published work shows how little is needed: in a set of phone locations, four places and hours were enough to tell apart 95% of the people (de Montjoye Y-A, Hidalgo CA, Verleysen M, Blondel VD. Unique in the Crowd. Scientific Reports 3, 1376, 2013).
