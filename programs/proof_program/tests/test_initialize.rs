use proof_program::{
    Course, Enrollment, Exam, ExamSession, GlobalConfig, User, MAX_QUESTIONS_PER_EXAM,
};

#[test]
fn account_sizes_fit_expected_limits() {
    assert_eq!(GlobalConfig::INIT_SPACE, 57);
    assert_eq!(User::INIT_SPACE, 110);
    assert_eq!(Course::INIT_SPACE, 222);
    assert_eq!(Enrollment::INIT_SPACE, 57);
    assert_eq!(Exam::INIT_SPACE, 7224);
    assert_eq!(ExamSession::INIT_SPACE, 108);
    assert!(Exam::INIT_SPACE < 10_240);
    assert!(ExamSession::INIT_SPACE < 10_240);
    assert_eq!(MAX_QUESTIONS_PER_EXAM, 16);
}
