use anchor_lang::prelude::*;

declare_id!("CEfAWP2kJ3TNBbJpY6FRQGKWhqAFWVGd7V19hc8jK9Do");

pub const GLOBAL_CONFIG_SEED: &[u8] = b"global-config";
pub const USER_SEED: &[u8] = b"user";
pub const COURSE_SEED: &[u8] = b"course";
pub const ENROLLMENT_SEED: &[u8] = b"enrollment";
pub const EXAM_SEED: &[u8] = b"exam";
pub const SESSION_SEED: &[u8] = b"session";

pub const MAX_NAME_LEN: usize = 64;
pub const MAX_COURSE_TITLE_LEN: usize = 100;
pub const MAX_EXAM_TITLE_LEN: usize = 100;
pub const MAX_QUESTION_TEXT_LEN: usize = 160;
pub const MAX_OPTION_TEXT_LEN: usize = 64;
pub const MAX_QUESTIONS_PER_EXAM: usize = 16;
pub const OPTIONS_PER_QUESTION: usize = 4;

#[program]
pub mod proof_program {
    use super::*;

    pub fn initialize(ctx: Context<Initialize>) -> Result<()> {
        let global_config = &mut ctx.accounts.global_config;
        global_config.authority = ctx.accounts.authority.key();
        global_config.course_counter = 0;
        global_config.exam_counter = 0;
        global_config.bump = ctx.bumps.global_config;
        Ok(())
    }

    pub fn register_user(ctx: Context<RegisterUser>, name: String, role: Role) -> Result<()> {
        validate_string_len(&name, MAX_NAME_LEN, LearningError::NameTooLong)?;

        let user = &mut ctx.accounts.user;
        user.authority = ctx.accounts.authority.key();
        user.name = name.clone();
        user.role = role.clone();
        user.bump = ctx.bumps.user;

        emit!(UserRegistered {
            authority: user.authority,
            name,
            role,
        });

        Ok(())
    }

    pub fn create_course(ctx: Context<CreateCourse>, course_id: u64, title: String) -> Result<()> {
        validate_string_len(
            &title,
            MAX_COURSE_TITLE_LEN,
            LearningError::CourseTitleTooLong,
        )?;
        require!(
            ctx.accounts.tutor_profile.role == Role::Tutor,
            LearningError::TutorOnly
        );

        let global_config = &mut ctx.accounts.global_config;
        let next_course_id = global_config
            .course_counter
            .checked_add(1)
            .ok_or(LearningError::MathOverflow)?;
        require_eq!(course_id, next_course_id, LearningError::InvalidCourseId);

        let course = &mut ctx.accounts.course;
        course.course_id = course_id;
        course.title = title.clone();
        course.tutor = ctx.accounts.tutor.key();
        course.tutor_name = ctx.accounts.tutor_profile.name.clone();
        course.active = true;
        course.bump = ctx.bumps.course;

        global_config.course_counter = next_course_id;

        emit!(CourseCreated {
            course_id,
            title,
            tutor: course.tutor,
        });

        Ok(())
    }

    pub fn enroll_in_course(ctx: Context<EnrollInCourse>) -> Result<()> {
        require!(
            ctx.accounts.student_profile.role == Role::Student,
            LearningError::StudentOnly
        );
        require!(ctx.accounts.course.active, LearningError::CourseInactive);

        let enrollment = &mut ctx.accounts.enrollment;
        enrollment.course_id = ctx.accounts.course.course_id;
        enrollment.student = ctx.accounts.student.key();
        enrollment.enrolled_at = Clock::get()?.unix_timestamp;
        enrollment.bump = ctx.bumps.enrollment;

        emit!(StudentEnrolled {
            course_id: enrollment.course_id,
            student: enrollment.student,
        });

        Ok(())
    }

    pub fn create_exam(
        ctx: Context<CreateExam>,
        exam_id: u64,
        title: String,
        questions: Vec<QuestionInput>,
    ) -> Result<()> {
        validate_string_len(&title, MAX_EXAM_TITLE_LEN, LearningError::ExamTitleTooLong)?;
        require!(
            ctx.accounts.tutor_profile.role == Role::Tutor,
            LearningError::TutorOnly
        );
        require!(ctx.accounts.course.active, LearningError::CourseInactive);
        require_keys_eq!(
            ctx.accounts.course.tutor,
            ctx.accounts.tutor.key(),
            LearningError::UnauthorizedTutor
        );
        require!(
            !questions.is_empty(),
            LearningError::QuestionCountOutOfRange
        );
        require!(
            questions.len() <= MAX_QUESTIONS_PER_EXAM,
            LearningError::QuestionCountOutOfRange
        );

        let global_config = &mut ctx.accounts.global_config;
        let next_exam_id = global_config
            .exam_counter
            .checked_add(1)
            .ok_or(LearningError::MathOverflow)?;
        require_eq!(exam_id, next_exam_id, LearningError::InvalidExamId);

        let mut normalized_questions = Vec::with_capacity(questions.len());
        for question in questions {
            normalized_questions.push(Question::from_input(question)?);
        }

        let exam = &mut ctx.accounts.exam;
        exam.exam_id = exam_id;
        exam.course_id = ctx.accounts.course.course_id;
        exam.tutor = ctx.accounts.tutor.key();
        exam.title = title.clone();
        exam.question_count = normalized_questions.len() as u16;
        exam.active = true;
        exam.questions = normalized_questions;
        exam.bump = ctx.bumps.exam;

        global_config.exam_counter = next_exam_id;

        emit!(ExamCreated {
            exam_id,
            course_id: exam.course_id,
            tutor: exam.tutor,
            question_count: exam.question_count,
        });

        Ok(())
    }

    pub fn take_exam(ctx: Context<TakeExam>, answers: Vec<u8>) -> Result<()> {
        require!(
            ctx.accounts.student_profile.role == Role::Student,
            LearningError::StudentOnly
        );
        require!(ctx.accounts.course.active, LearningError::CourseInactive);
        require!(ctx.accounts.exam.active, LearningError::ExamInactive);
        require_eq!(
            ctx.accounts.exam.course_id,
            ctx.accounts.course.course_id,
            LearningError::CourseExamMismatch
        );

        let questions = &ctx.accounts.exam.questions;
        require_eq!(
            answers.len(),
            questions.len(),
            LearningError::InvalidAnswerCount
        );

        let mut score: u16 = 0;
        let mut correctness = Vec::with_capacity(answers.len());

        for (answer, question) in answers.iter().zip(questions.iter()) {
            require!(*answer <= 3, LearningError::AnswerOutOfRange);
            let is_correct = *answer == question.correct_answer_index;
            if is_correct {
                score = score.checked_add(1).ok_or(LearningError::MathOverflow)?;
            }
            correctness.push(is_correct);
        }

        let session = &mut ctx.accounts.session;
        session.exam_id = ctx.accounts.exam.exam_id;
        session.course_id = ctx.accounts.course.course_id;
        session.student = ctx.accounts.student.key();
        session.answers = answers.clone();
        session.score = score;
        session.correctness = correctness;
        session.completed = true;
        session.completed_at = Clock::get()?.unix_timestamp;
        session.bump = ctx.bumps.session;

        emit!(ExamCompleted {
            exam_id: session.exam_id,
            course_id: session.course_id,
            student: session.student,
            score,
        });

        Ok(())
    }
}

#[derive(Accounts)]
pub struct Initialize<'info> {
    #[account(mut)]
    pub authority: Signer<'info>,
    #[account(
        init,
        payer = authority,
        space = GlobalConfig::INIT_SPACE,
        seeds = [GLOBAL_CONFIG_SEED],
        bump
    )]
    pub global_config: Account<'info, GlobalConfig>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct RegisterUser<'info> {
    #[account(mut)]
    pub authority: Signer<'info>,
    #[account(
        init,
        payer = authority,
        space = User::INIT_SPACE,
        seeds = [USER_SEED, authority.key().as_ref()],
        bump
    )]
    pub user: Account<'info, User>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
#[instruction(course_id: u64, _title: String)]
pub struct CreateCourse<'info> {
    #[account(mut)]
    pub tutor: Signer<'info>,
    #[account(
        seeds = [USER_SEED, tutor.key().as_ref()],
        bump = tutor_profile.bump
    )]
    pub tutor_profile: Account<'info, User>,
    #[account(
        mut,
        seeds = [GLOBAL_CONFIG_SEED],
        bump = global_config.bump
    )]
    pub global_config: Account<'info, GlobalConfig>,
    #[account(
        init,
        payer = tutor,
        space = Course::INIT_SPACE,
        seeds = [COURSE_SEED, &course_id.to_le_bytes()],
        bump
    )]
    pub course: Account<'info, Course>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct EnrollInCourse<'info> {
    #[account(mut)]
    pub student: Signer<'info>,
    #[account(
        seeds = [USER_SEED, student.key().as_ref()],
        bump = student_profile.bump
    )]
    pub student_profile: Account<'info, User>,
    #[account(
        seeds = [COURSE_SEED, &course.course_id.to_le_bytes()],
        bump = course.bump,
        constraint = course.active @ LearningError::CourseInactive
    )]
    pub course: Account<'info, Course>,
    #[account(
        init,
        payer = student,
        space = Enrollment::INIT_SPACE,
        seeds = [ENROLLMENT_SEED, &course.course_id.to_le_bytes(), student.key().as_ref()],
        bump
    )]
    pub enrollment: Account<'info, Enrollment>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
#[instruction(exam_id: u64, _title: String, _questions: Vec<QuestionInput>)]
pub struct CreateExam<'info> {
    #[account(mut)]
    pub tutor: Signer<'info>,
    #[account(
        seeds = [USER_SEED, tutor.key().as_ref()],
        bump = tutor_profile.bump
    )]
    pub tutor_profile: Account<'info, User>,
    #[account(
        mut,
        seeds = [GLOBAL_CONFIG_SEED],
        bump = global_config.bump
    )]
    pub global_config: Account<'info, GlobalConfig>,
    #[account(
        seeds = [COURSE_SEED, &course.course_id.to_le_bytes()],
        bump = course.bump
    )]
    pub course: Account<'info, Course>,
    #[account(
        init,
        payer = tutor,
        space = Exam::INIT_SPACE,
        seeds = [EXAM_SEED, &exam_id.to_le_bytes()],
        bump
    )]
    pub exam: Account<'info, Exam>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct TakeExam<'info> {
    #[account(mut)]
    pub student: Signer<'info>,
    #[account(
        seeds = [USER_SEED, student.key().as_ref()],
        bump = student_profile.bump
    )]
    pub student_profile: Account<'info, User>,
    #[account(
        seeds = [COURSE_SEED, &course.course_id.to_le_bytes()],
        bump = course.bump,
        constraint = course.active @ LearningError::CourseInactive
    )]
    pub course: Account<'info, Course>,
    #[account(
        seeds = [ENROLLMENT_SEED, &course.course_id.to_le_bytes(), student.key().as_ref()],
        bump = enrollment.bump,
        constraint = enrollment.course_id == course.course_id @ LearningError::NotEnrolled
    )]
    pub enrollment: Account<'info, Enrollment>,
    #[account(
        seeds = [EXAM_SEED, &exam.exam_id.to_le_bytes()],
        bump = exam.bump,
        constraint = exam.course_id == course.course_id @ LearningError::CourseExamMismatch,
        constraint = exam.active @ LearningError::ExamInactive
    )]
    pub exam: Account<'info, Exam>,
    #[account(
        init,
        payer = student,
        space = ExamSession::INIT_SPACE,
        seeds = [SESSION_SEED, &exam.exam_id.to_le_bytes(), student.key().as_ref()],
        bump
    )]
    pub session: Account<'info, ExamSession>,
    pub system_program: Program<'info, System>,
}

#[account]
pub struct GlobalConfig {
    pub authority: Pubkey,
    pub course_counter: u64,
    pub exam_counter: u64,
    pub bump: u8,
}

impl GlobalConfig {
    pub const INIT_SPACE: usize = 8 + 32 + 8 + 8 + 1;
}

#[account]
pub struct User {
    pub authority: Pubkey,
    pub name: String,
    pub role: Role,
    pub bump: u8,
}

impl User {
    pub const INIT_SPACE: usize = 8 + 32 + string_space(MAX_NAME_LEN) + 1 + 1;
}

#[account]
pub struct Course {
    pub course_id: u64,
    pub title: String,
    pub tutor: Pubkey,
    pub tutor_name: String,
    pub active: bool,
    pub bump: u8,
}

impl Course {
    pub const INIT_SPACE: usize =
        8 + 8 + string_space(MAX_COURSE_TITLE_LEN) + 32 + string_space(MAX_NAME_LEN) + 1 + 1;
}

#[account]
pub struct Enrollment {
    pub course_id: u64,
    pub student: Pubkey,
    pub enrolled_at: i64,
    pub bump: u8,
}

impl Enrollment {
    pub const INIT_SPACE: usize = 8 + 8 + 32 + 8 + 1;
}

#[account]
pub struct Exam {
    pub exam_id: u64,
    pub course_id: u64,
    pub tutor: Pubkey,
    pub title: String,
    pub question_count: u16,
    pub active: bool,
    pub questions: Vec<Question>,
    pub bump: u8,
}

impl Exam {
    pub const INIT_SPACE: usize = 8
        + 8
        + 8
        + 32
        + string_space(MAX_EXAM_TITLE_LEN)
        + 2
        + 1
        + vec_space(
            question_space(MAX_QUESTION_TEXT_LEN, MAX_OPTION_TEXT_LEN),
            MAX_QUESTIONS_PER_EXAM,
        )
        + 1;
}

#[account]
pub struct ExamSession {
    pub exam_id: u64,
    pub course_id: u64,
    pub student: Pubkey,
    pub answers: Vec<u8>,
    pub score: u16,
    pub correctness: Vec<bool>,
    pub completed: bool,
    pub completed_at: i64,
    pub bump: u8,
}

impl ExamSession {
    pub const INIT_SPACE: usize = 8
        + 8
        + 8
        + 32
        + vec_space(1, MAX_QUESTIONS_PER_EXAM)
        + 2
        + vec_space(1, MAX_QUESTIONS_PER_EXAM)
        + 1
        + 8
        + 1;
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug, PartialEq, Eq)]
pub enum Role {
    Tutor,
    Student,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug)]
pub struct QuestionInput {
    pub text: String,
    pub options: Vec<String>,
    pub correct_answer_index: u8,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug)]
pub struct Question {
    pub text: String,
    pub options: Vec<String>,
    pub correct_answer_index: u8,
}

impl Question {
    pub fn from_input(input: QuestionInput) -> Result<Self> {
        validate_string_len(
            &input.text,
            MAX_QUESTION_TEXT_LEN,
            LearningError::QuestionTextTooLong,
        )?;
        require_eq!(
            input.options.len(),
            OPTIONS_PER_QUESTION,
            LearningError::InvalidOptionCount
        );
        require!(
            input.correct_answer_index <= 3,
            LearningError::AnswerOutOfRange
        );

        for option in &input.options {
            validate_string_len(
                option,
                MAX_OPTION_TEXT_LEN,
                LearningError::OptionTextTooLong,
            )?;
        }

        Ok(Self {
            text: input.text,
            options: input.options,
            correct_answer_index: input.correct_answer_index,
        })
    }
}

#[event]
pub struct UserRegistered {
    pub authority: Pubkey,
    pub name: String,
    pub role: Role,
}

#[event]
pub struct CourseCreated {
    pub course_id: u64,
    pub title: String,
    pub tutor: Pubkey,
}

#[event]
pub struct StudentEnrolled {
    pub course_id: u64,
    pub student: Pubkey,
}

#[event]
pub struct ExamCreated {
    pub exam_id: u64,
    pub course_id: u64,
    pub tutor: Pubkey,
    pub question_count: u16,
}

#[event]
pub struct ExamCompleted {
    pub exam_id: u64,
    pub course_id: u64,
    pub student: Pubkey,
    pub score: u16,
}

#[error_code]
pub enum LearningError {
    #[msg("Only tutors can perform this action.")]
    TutorOnly,
    #[msg("Only students can perform this action.")]
    StudentOnly,
    #[msg("The provided name exceeds the maximum length.")]
    NameTooLong,
    #[msg("The provided course title exceeds the maximum length.")]
    CourseTitleTooLong,
    #[msg("The provided exam title exceeds the maximum length.")]
    ExamTitleTooLong,
    #[msg("The provided question text exceeds the maximum length.")]
    QuestionTextTooLong,
    #[msg("The provided option text exceeds the maximum length.")]
    OptionTextTooLong,
    #[msg("Course IDs must match the next global counter value.")]
    InvalidCourseId,
    #[msg("Exam IDs must match the next global counter value.")]
    InvalidExamId,
    #[msg("Only the tutor who owns the course can manage its exams.")]
    UnauthorizedTutor,
    #[msg("The course is inactive.")]
    CourseInactive,
    #[msg("The exam is inactive.")]
    ExamInactive,
    #[msg("The student is not enrolled in this course.")]
    NotEnrolled,
    #[msg("The exam does not belong to the provided course.")]
    CourseExamMismatch,
    #[msg("The number of questions is outside the supported range.")]
    QuestionCountOutOfRange,
    #[msg("Each question must have exactly four options.")]
    InvalidOptionCount,
    #[msg("The submitted answer count does not match the exam.")]
    InvalidAnswerCount,
    #[msg("Each submitted answer must be between 0 and 3.")]
    AnswerOutOfRange,
    #[msg("Math overflow occurred.")]
    MathOverflow,
}

fn validate_string_len(value: &str, max_len: usize, error: LearningError) -> Result<()> {
    if value.len() > max_len {
        return Err(error.into());
    }
    Ok(())
}

const fn string_space(max_len: usize) -> usize {
    4 + max_len
}

const fn vec_space(element_space: usize, max_items: usize) -> usize {
    4 + (element_space * max_items)
}

const fn question_space(max_question_len: usize, max_option_len: usize) -> usize {
    string_space(max_question_len)
        + vec_space(string_space(max_option_len), OPTIONS_PER_QUESTION)
        + 1
}
