# Help from a language model

A person can write in their own words what a table needs. A language model answers with steps, and the app shows each step as a normal preview. This help is optional and off at the start. Without it, nothing is missing from the path. Each claim has the name of the test that shows it. A claim without a name is not tested, and "Known limits" says so.

The model never decides. It cannot change a type, a name, a key, a relation or the protection of a column. It cannot save. It proposes steps, and the person accepts or closes each one.

## What is sent

The app sends one text. The person sees this exact text before every request. The app builds the text again when the person sends it, and it refuses the request when the two texts differ. So only a text that the person read can leave the computer. (`a_request_sends_only_the_text_that_the_person_saw_and_only_proposes_steps`)

The text has:

- The instructions and the list of step kinds that an answer can use.
- For each column: its id, its name, its type, the count of rows, of empty cells and of different values, and the longest length.
- For a text column: at most 3 shapes, such as `AAAA999999`. A shape says where letters and digits are. It has no letter and no digit of a value.
- The words of the person.

The text never has a value of a cell, a common value, a smallest or largest value, the name of the table, the name of a file, or another table. (`the_text_for_a_model_has_no_value_also_when_a_header_is_one`, `a_shape_that_can_be_a_value_is_not_sent`, `the_text_has_names_types_counts_and_shapes`)

A shape is sent only when at least 5% of the cells have it, and at least 5 cells. A rare shape can describe one person. (`a_shape_of_few_cells_is_not_sent`)

The name of a column can be private too. The screen says so, and it has a choice to send no names. Then the text has only the ids. A name that looks like a value is never sent: a name that is equal to one of the common values that the app knows of a column, a name that a pivot step made from a value, a name with an `@`, or a name with 6 or more digits. (`a_name_that_a_step_made_from_a_value_is_not_sent`) The text says how many names were left out. (`a_name_of_a_column_that_looks_like_a_value_is_found`, `the_text_for_a_model_has_no_value_also_when_a_header_is_one`)

The words of the person are sent as the person wrote them. A value that the person writes there leaves the computer. The request has a limit of 2,000 letters. (`a_request_that_is_too_long_is_refused`)

## What an answer can do

An answer is JSON with a list of at most 8 steps. Each step must have the shape of a step of the recipe. The app refuses the complete answer, with one reason, when:

- It is not JSON, or it is not a list of steps.
- A step has an unknown kind or a field that the kind does not have. So SQL, a path or a script has no place in an answer.
- A step is a formula, a rule, a lookup or a pivot. These kinds hold text that only a person writes.
- A name of a new column has other signs than letters, digits, spaces, `_` and `-`, or more than 60 letters.
- A step has a value that is not in the words of the person as whole words. So a model cannot bring in a value from a name of a column or from its own memory, and a part of a longer word is not enough. (`a_value_is_said_only_as_whole_words`)
- A step does not fit the table, for example because a column does not exist.

(`an_answer_that_is_more_than_known_steps_is_refused_with_its_reason`)

The names of columns are data. A name can have text that tries to give orders to the model. This cannot do more than change the proposed steps, because the app accepts nothing else from an answer. No text of the model appears on the screen.

A checked answer changes nothing. The app tries the steps on a copy of the state, and it gives them back as a list. Each step then opens as a form with its preview, one after the other. (`an_answer_becomes_proposed_steps_and_changes_nothing`)

A later step can use a column that an earlier step of the same answer makes. Such a column has no id until the person accepts the step that makes it. So the app checks each step again when it opens, for the table as it is at that moment. When the person did not accept the earlier step, the later step does not open, and the steps that still wait are dropped. It never opens on another column. (`a_step_after_one_that_was_not_accepted_never_opens_on_another_column`)

## Ways to connect

The way is a file of this computer. It is not part of a project or of a recipe, so a recipe of another person cannot turn the help on. A missing or damaged file means off. (`without_a_decision_no_way_to_a_model_is_chosen`)

| Way            | What happens                                                                                                              |
| -------------- | ------------------------------------------------------------------------------------------------------------------------- |
| Off            | No request. The screen Clean shows nothing about a model.                                                                 |
| Copy and paste | The app sends nothing. The person copies the text into a program of their choice and pastes the answer.                   |
| A service      | The app sends the text to the address that the person wrote, with their key. The address must use `https`.                |
| This computer  | The app sends the text to a server on the same computer, without a key. The address must be `localhost` or a loopback IP. |

Only the Rust part of the app can send. The window cannot contact any address. A request goes only to the chosen address: the app follows no redirect and uses no proxy. An address with a user name, a password, a query or a fragment is refused. An address without encryption is accepted only on this computer. (`a_redirect_is_not_followed`, `an_address_without_encryption_is_only_accepted_on_this_computer`, `nothing_is_sent_when_the_model_or_the_key_cannot_be_used`)

The key of a service is in a file that only the owner can read. The file belongs to one complete request address. When the address changes, the app has no key for the new address, so a key never goes to another place. (`a_key_belongs_to_one_address_and_an_address_must_be_safe`)

The app knows two forms of request. They were written from the official documentation of 2026-12-29.

| Form             | Request                                                                                               | Answer that is read                                |
| ---------------- | ----------------------------------------------------------------------------------------------------- | -------------------------------------------------- |
| Messages         | `POST {address}/v1/messages` with the headers `x-api-key` and `anthropic-version`                     | The text blocks of `content`, when the turn ended. |
| Chat completions | `POST {address}/chat/completions` with the header `Authorization: Bearer`, or no key on this computer | `choices[0].message.content`                       |

(`the_messages_form_sends_its_headers_and_reads_the_text_after_the_thinking`, `the_chat_form_sends_the_key_as_a_bearer_and_no_key_when_there_is_none`)

The person writes the name of the model. The app has no list of models.

An answer that the service cut short, declined or did not finish is refused. An answer larger than 1 MiB, or later than 240 seconds, is refused. When a service refuses a request, the app shows the kind of the problem and never the text of the service, because that text can repeat what was sent. (`an_answer_that_is_not_a_complete_text_is_refused`, `an_answer_that_is_too_large_or_too_slow_is_refused`, `a_refused_request_keeps_its_kind_and_no_text_of_the_server`)

The command `datasmith` has no part of this. A pipeline folder never contacts a model.

## Known limits

- Nobody measured how often a real model gives the correct steps. The screen says so. The tests use invented answers. They show what the app does with an answer, not how good a model is. For 30 usual requests, 15 in English and 15 in Spanish, an invented answer passes the checks and its steps give the known result. (`fifteen_requests_in_english_give_the_known_result`, `fifteen_requests_in_spanish_give_the_known_result`)
- No test made a request to a real service. The tests use a server on the same computer without encryption.
- The encrypted connection uses the `ring` provider of `rustls`. It has no key exchange that resists a quantum computer.
- The app knows the 12 most common values of each column and one example of each shape, not every value. A name of a column that is a value, but is not one of these and has no `@` and fewer than 6 digits, is sent as a name. This happens when a file has no header and its first row is a rare value. The person sees the names in the text, and the choice to send no names exists for this.
- A value in a step must be in the words as whole words, but the app does not understand the sentence. "Do not remove Leon" allows a step that removes Leon. The preview shows what the step does.
- The counts in the text come from the files. They are not the counts after the steps of the table.
- When a proposed step does not open, all the steps that wait are dropped, also those that did not need the missing column.
- The key of a service stays in its file when the person chooses another way or another address. The app forgets it only when the person presses the button for that address.
- The address on the button comes from the way at the moment the window read it. A way that changes in another window is used for the next request.
- On Windows, the file of the key has the permissions of its folder. The app sets no own permissions there.
- A request cannot be stopped from the screen. It ends after 240 seconds at the latest.
- A computer that reaches the internet only through a proxy cannot reach a service.
- The app trusts that `localhost` is this computer.
- The forms of other local servers than Ollama were not read. They work when they follow the chat completions form.
