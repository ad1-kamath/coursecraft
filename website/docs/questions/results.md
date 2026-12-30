---
title: Quiz results slide, retry, review and certificate
description: Show learners their score at the end of a quiz in CourseCraft, let them try again or look back at their answers, and give a certificate to print.
---

# Results and certificates

After the last question, people want to know how it went. A results slide shows the score and tells them whether they passed. From there they can look back at their answers, try again or print a certificate.

## Add a results slide

1. Click the last question.
2. Choose **Slides > Results Slide**.

The slide shows **Your score**, the points and the passing score, all filled in by CourseCraft. You can change the words, the colours and the places as on any slide.

![The results slide in the preview, with the score and the message Congratulations, you passed](images/results-passed.webp)

It has two layers, and learners see the one that applies to them.

| Layer | What it says | Buttons |
|---|---|---|
| **Passed** | *Congratulations, you passed.* | **Review quiz**, **Finish** |
| **Failed** | *You did not pass this time.* | **Retry quiz**, **Review quiz** |

To change a message, open its layer in the **Slide Layers** panel. For someone who didn’t pass, say what to read again before the next attempt. You set the passing score in [Points, attempts and time](/docs/questions/scoring).

## Let learners try again

**Retry quiz** erases the answers and goes back to the first question.

![A learner fails with 20 per cent, clicks Retry quiz and is back at the first question](images/results-retry.mp4)

If the questions come from a [question bank](/docs/questions/banks), new ones are drawn.

To limit how many times, choose **File > Course Info… > Quiz** and set **Attempts**. After the last attempt the questions close and can’t be answered any more. If you don’t want people to try again at all, delete the button on the **Failed** layer.

## Let learners look back at their answers

**Review quiz** goes through the questions learners have answered. A bar at the top says whether the answer was right and how many points it gave. On the slide, green and red marks show what was right and what was wrong, and **Correct answer** says what it should have been. Survey questions show only what the learner answered. Nothing can be changed. The last **Next** goes back to the results, and the × leaves the review at any time.

![A question in the review, with the wrong answer and the right one marked](images/results-review.webp)

In **Course Info… > Quiz**, under **Review**:

- **Show the correct answers** shows what the right answer was. Untick it if people can still try again.
- **Show only the wrong answers** skips the questions they got right.

## Give a certificate

A certificate is a slide with the learner’s name, the course, the score and the date.

1. Click the results slide.
2. Choose **Slides > Certificate**. The new slide comes after it.
3. Change the words, add your logo and a signature.

![The certificate in the editor, with the places for the name, the course, the score and the date](images/results-certificate.webp)

The words between per cent signs, such as `%Learner.Name%`, are places that CourseCraft fills in when the course plays. Leave them as they are. See [Links, symbols and values in text](/docs/objects/special-text).

The **Print** button prints the slide, and leaves itself out. Learners can also choose to save it as a PDF, if their computer offers it.

::: warning The name comes from your learning platform
In the preview, and in a course published for the web, there is no name, because nobody has signed in. Test the certificate on your platform.
:::

### Only for those who pass

The certificate is a slide like the others, so anyone who clicks **Next** on the results slide reaches it. To give it only to those who passed:

1. On the results slide, open the layer **Passed** and add a button: *Your certificate*.
2. Give it a [trigger](/docs/interact/triggers) that jumps to the certificate.
3. Select the results slide and, in **Properties > Slide > Player overrides**, set **Navigation buttons** to **Off**.
4. Select the certificate and, in **Properties > Slide**, tick **Hide from navigation**, so that it isn’t in the menu.

## Print the results

A list of all the questions with their answers can be useful as a proof. Add a button to the results slide, and give it a trigger with the action **Print results**. The page has the name, the date, the score and each question with the answer given. The right answers are on it only when there are no attempts left.

This works in the published course, not in the preview.

## More than one quiz in a course

A course can have a quiz at the end of each part, each with its own score.

1. Add a results slide at the end of each part.
2. Choose **File > Course Info… > Quiz**.
3. Under **Quizzes with their own results slide**, choose **Add a quiz for a results slide…** and pick the slide.
4. Give the quiz a name and tick its **Questions**.

![A quiz with its own results slide, its time limit and the list of questions that count in it](images/results-quizzes.webp)

Each quiz has its own passing score, attempts, time limit and review. **This quiz sends its score to the LMS** says which one your learning platform receives.

## Next

- [When a course is complete](/docs/publish/completion): what your learning platform records.
- [Preview](/docs/check/preview): try the quiz from the first question.
